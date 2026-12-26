//! Pruebas de integración de la fachada de `reins_core` (`core/src/lib.rs`): estado, plan,
//! aplicación, composición, catálogo corporativo, análisis de propuestas, importaciones con
//! revisión, asistente, verificación, vista previa de instrucciones y adopción.
//!
//! Cada prueba usa un directorio personal temporal y nunca toca la configuración real.
//! Los agentes son scripts falsos (`claude` y `codex`) en una carpeta propia que se pasa
//! como `Paths::search_path`: así ninguna prueba lanza los clientes reales, ni siquiera
//! `--version`. Cada script guarda el prompt que recibe y responde con el archivo de
//! respuesta que prepara la prueba.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

mod common;

use reins_core::agent::Cancel;
use reins_core::ai::{ChatRole, ChatTurn};
use reins_core::compose::{CompositionEdit, PieceKind};
use reins_core::layer::{Origin, Provider, SecurityPolicy};
use reins_core::library::{self, ImportOptions, ImportSource, Scope};
use reins_core::settings::{EffectiveSecurity, Settings};
use reins_core::{ChatAttachments, Paths, corporate, migrate, profile};

/// Directorio personal temporal con agentes falsos.
struct Sandbox {
    _dir: tempfile::TempDir,
    paths: Paths,
    bin: PathBuf,
}

/// Agente falso en `bin`: responde a `--version` y, en cualquier otro caso, guarda el prompt
/// (entrada estándar) y devuelve el archivo de respuesta. Si la prueba no preparó respuesta,
/// el agente termina con error. Usa rutas absolutas porque el agente recibe como `PATH` solo
/// la carpeta de los agentes falsos.
fn fake_agent(bin: &Path, name: &str) {
    let prompt = bin.join(format!("{name}.prompt"));
    let reply = bin.join(format!("{name}.reply"));
    let (prompt, reply) = (prompt.display(), reply.display());
    let sh = format!(
        "if [ \"$1\" = \"--version\" ]; then echo \"{name} 9.9.9 (falso)\"; exit 0; fi\n\
         /bin/cat > \"{prompt}\"\nexec /bin/cat \"{reply}\""
    );
    let cmd = format!(
        "if \"%~1\"==\"--version\" goto version\n\
         {} \"^\" > \"{prompt}\"\n\
         if not exist \"{reply}\" exit /b 1\n\
         type \"{reply}\"\n\
         exit /b 0\n\
         :version\n\
         echo {name} 9.9.9 (falso)\n\
         exit /b 0",
        common::FINDSTR
    );
    common::fake_bin(bin, name, &sh, &cmd);
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        let bin = dir.path().join("fake-bin");
        fs::create_dir_all(&bin).unwrap();
        for name in ["claude", "codex"] {
            fake_agent(&bin, name);
        }
        paths.search_path = Some(bin.clone().into_os_string());
        fs::create_dir_all(&paths.claude_dir).unwrap();
        fs::create_dir_all(&paths.codex_dir).unwrap();
        Sandbox {
            _dir: dir,
            paths,
            bin,
        }
    }

    fn home(&self) -> &Path {
        &self.paths.home
    }

    /// Prepara la respuesta de texto del agente: Claude la envuelve en su JSON de salida;
    /// Codex la devuelve tal cual.
    fn reply(&self, provider: Provider, text: &str) {
        match provider {
            Provider::Claude => fs::write(
                self.bin.join("claude.reply"),
                serde_json::json!({ "type": "result", "result": text, "is_error": false })
                    .to_string(),
            )
            .unwrap(),
            Provider::Codex => fs::write(self.bin.join("codex.reply"), text).unwrap(),
        }
    }

    /// Prompt que recibió el agente en su última llamada.
    fn prompt(&self, provider: Provider) -> String {
        fs::read_to_string(self.bin.join(format!("{}.prompt", provider.id()))).unwrap()
    }

    /// Crea y activa un perfil con `text`.
    fn active_profile(&self, name: &str, text: &str) -> String {
        let id = profile::create(&self.paths, name, None).unwrap();
        profile::save_text(&self.paths, &id, text).unwrap();
        profile::activate(&self.paths, Some(&id)).unwrap();
        id
    }

    /// Skill de origen fuera de Reins, con un archivo extra opcional.
    fn skill_source(&self, name: &str, extra: Option<(&str, &str)>) -> PathBuf {
        let dir = self.home().join("origen").join(name);
        write(
            &dir.join("SKILL.md"),
            &format!("---\nname: {name}\ndescription: Skill de prueba {name}\n---\nCuerpo\n"),
        );
        if let Some((file, content)) = extra {
            write(&dir.join(file), content);
        }
        dir
    }

    /// Importa una carpeta sin revisión con agente.
    fn import(&self, source: PathBuf) -> library::ImportReport {
        library::import(
            &self.paths,
            &ImportSource::Folder { path: source },
            &ImportOptions::default(),
            &EffectiveSecurity::default(),
            None,
        )
        .unwrap()
    }

    /// Crea el corporativo «Acme» con la política `text` y lo deja activo.
    fn policy(&self, text: &str) -> String {
        migrate::ensure(&self.paths).unwrap();
        let id = corporate::create(&self.paths, "Acme").unwrap();
        profile::save_policy_text(&self.paths, text).unwrap();
        id
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn cancel() -> Cancel {
    Cancel::default()
}

// ------------------------------------------------------------------ estado, plan y aplicación

/// `status`, `plan`, `apply`, `conflicts` y `env_status` detectan los clientes con el `PATH`
/// de búsqueda de `Paths` (aquí, los agentes falsos) y avisan de las variables que faltan.
#[test]
fn facade_detects_clients_plans_applies_and_reports_env() {
    let sb = Sandbox::new();
    sb.active_profile(
        "Personal",
        "schema = 1\nproviders = [\"claude\"]\n\n[meta]\nname = \"Personal\"\n\n[[env]]\nname = \"ACME_FAKE_TOKEN_FOR_TESTS\"\ndescription = \"Token de prueba\"\n\n[[hooks]]\nname = \"fmt-on-save\"\nevent = \"PostToolUse\"\nmatcher = \"Edit\"\ncommand = \"echo fmt\"\n",
    );

    let status = reins_core::status(&sb.paths).unwrap();
    let claude = status
        .detections
        .iter()
        .find(|d| d.provider == Provider::Claude)
        .unwrap();
    assert_eq!(
        claude.binary.as_deref(),
        Some(common::fake_bin_path(&sb.bin, "claude").as_path())
    );
    assert_eq!(claude.version.as_deref(), Some("claude 9.9.9 (falso)"));
    assert_eq!(status.active_profile.as_ref().unwrap().1, "Personal");
    assert!(status.policy.is_none());
    // Una variable declarada sin usuarios la «usa la configuración».
    assert_eq!(status.env.missing, vec!["ACME_FAKE_TOKEN_FOR_TESTS"]);
    let finding = status
        .findings
        .iter()
        .find(|f| f.subject == "env.ACME_FAKE_TOKEN_FOR_TESTS")
        .unwrap();
    assert!(
        finding.message.contains("la usa la configuración"),
        "{finding:?}"
    );

    let plan = reins_core::plan(&sb.paths).unwrap();
    assert!(plan.can_apply(), "{:#?}", plan.findings);
    let report = reins_core::apply(&sb.paths).unwrap();
    assert!(report.applied > 0);
    let settings = fs::read_to_string(sb.paths.claude_dir.join("settings.json")).unwrap();
    assert!(settings.contains("echo fmt"), "{settings}");

    assert!(reins_core::conflicts(&sb.paths).unwrap().is_empty());
    let env = reins_core::env_status(&sb.paths).unwrap();
    assert!(
        env.requirements
            .iter()
            .any(|r| r.name == "ACME_FAKE_TOKEN_FOR_TESTS" && !r.in_store)
    );
}

/// Un perfil y una política sin `[meta]` se muestran con el identificador y un nombre
/// genérico; las skills sin `path` se resuelven a su carpeta de la biblioteca.
#[test]
fn status_names_layers_without_meta_and_resolves_skill_paths() {
    let sb = Sandbox::new();
    migrate::ensure(&sb.paths).unwrap();
    corporate::create(&sb.paths, "Acme").unwrap();
    // Escritos a mano en el esquema 1 (después de la migración, que ya no los toca).
    write(
        &sb.paths.corporate_policy(),
        "schema = 1\n\n[[skills]]\nname = \"regla-acme\"\n",
    );
    write(
        &profile::profile_file(&sb.paths, "suelto"),
        "schema = 1\n\n[[skills]]\nname = \"pdf\"\n",
    );
    profile::activate(&sb.paths, Some("suelto")).unwrap();

    let status = reins_core::status(&sb.paths).unwrap();
    assert_eq!(
        status.active_profile,
        Some(("suelto".to_string(), "suelto".to_string()))
    );
    assert_eq!(status.policy.as_deref(), Some("Política corporativa"));
    let path_of = |name: &str| {
        status
            .effective
            .skills
            .iter()
            .find(|s| s.value.name == name)
            .and_then(|s| s.value.path.clone())
            .unwrap()
    };
    assert_eq!(
        path_of("pdf"),
        library::skill_dir(&sb.paths, Scope::Personal, "pdf")
    );
    assert_eq!(
        path_of("regla-acme"),
        library::skill_dir(&sb.paths, Scope::Corporate, "regla-acme")
    );
}

// ------------------------------------------------------------------ composición

/// Un perfil y una política del esquema 1 se convierten antes de editar su composición; en
/// la política, un cambio que no es una conexión se aplica tal cual.
#[test]
fn edit_composition_converts_schema_one_layers_first() {
    let sb = Sandbox::new();
    migrate::ensure(&sb.paths).unwrap();
    write(
        &sb.paths.catalog_dir().join("agents/revisor/agent.toml"),
        "description = \"Revisa diffs.\"\ninstructions = \"Revisa sin editar.\"\n",
    );
    write(
        &profile::profile_file(&sb.paths, "personal"),
        "schema = 1\n\n[meta]\nname = \"Personal\"\n",
    );
    let connect = CompositionEdit::Connect {
        kind: PieceKind::Agent,
        name: "revisor".into(),
        to: None,
        exclusive: false,
        codex: None,
        corporate: false,
    };
    reins_core::edit_composition(&sb.paths, "personal", &connect).unwrap();
    let text = profile::load_text(&sb.paths, "personal").unwrap();
    assert!(text.starts_with("schema = 2"), "{text}");
    assert!(text.contains("[agents.revisor]"), "{text}");

    corporate::create(&sb.paths, "Acme").unwrap();
    write(
        &sb.paths.corporate_policy(),
        "schema = 1\n\n[meta]\nname = \"Acme\"\n",
    );
    reins_core::edit_composition(&sb.paths, profile::POLICY_TARGET, &connect).unwrap();
    let policy = profile::load_policy_text(&sb.paths).unwrap().unwrap();
    assert!(policy.starts_with("schema = 2"), "{policy}");
    assert!(policy.contains("[agents.revisor]"), "{policy}");

    let disconnect = CompositionEdit::Disconnect {
        kind: PieceKind::Agent,
        name: "revisor".into(),
        from: None,
    };
    reins_core::edit_composition(&sb.paths, profile::POLICY_TARGET, &disconnect).unwrap();
    let policy = profile::load_policy_text(&sb.paths).unwrap().unwrap();
    assert!(!policy.contains("revisor"), "{policy}");
}

/// Copiar al catálogo corporativo exige un corporativo activo, copia cada tipo de pieza
/// (carpetas y archivos), no pisa una pieza que ya existe y rechaza nombres inválidos o
/// piezas que no están en el catálogo personal.
#[test]
fn copy_to_corporate_catalog_copies_every_kind_once() {
    let sb = Sandbox::new();
    migrate::ensure(&sb.paths).unwrap();
    let err =
        reins_core::copy_to_corporate_catalog(&sb.paths, PieceKind::Skill, "pdf").unwrap_err();
    assert!(
        err.to_string().contains("no hay corporativo activo"),
        "{err}"
    );

    let own = profile::personal_catalog(&sb.paths);
    write(
        &own.skill_dir("pdf").join("SKILL.md"),
        "---\nname: pdf\ndescription: PDFs.\n---\n",
    );
    write(
        &own.agent_dir("revisor").join("agent.toml"),
        "description = \"Revisa.\"\ninstructions = \"Revisa.\"\n",
    );
    write(
        &own.mcp_file("docs"),
        "type = \"http\"\nurl = \"https://docs.example/mcp\"\n",
    );
    write(
        &own.hook_dir("fmt").join("hook.toml"),
        "event = \"Stop\"\ncommand = \"echo fmt\"\n",
    );
    write(&own.instructions_file("reglas"), "# Reglas personales\n");
    corporate::create(&sb.paths, "Acme").unwrap();
    let corp = profile::corporate_catalog(&sb.paths);
    // Ya existe en el corporativo: no se sobrescribe.
    write(&corp.instructions_file("reglas"), "# Reglas de Acme\n");

    for (kind, name) in [
        (PieceKind::Skill, "pdf"),
        (PieceKind::Agent, "revisor"),
        (PieceKind::Mcp, "docs"),
        (PieceKind::Hook, "fmt"),
        (PieceKind::Instructions, "reglas"),
    ] {
        reins_core::copy_to_corporate_catalog(&sb.paths, kind, name).unwrap();
    }
    assert!(corp.skill_dir("pdf").join("SKILL.md").is_file());
    assert!(corp.agent_dir("revisor").join("agent.toml").is_file());
    assert!(
        fs::read_to_string(corp.mcp_file("docs"))
            .unwrap()
            .contains("docs.example")
    );
    assert!(corp.hook_dir("fmt").join("hook.toml").is_file());
    assert_eq!(
        fs::read_to_string(corp.instructions_file("reglas")).unwrap(),
        "# Reglas de Acme\n"
    );

    let err =
        reins_core::copy_to_corporate_catalog(&sb.paths, PieceKind::Mcp, "No Vale").unwrap_err();
    assert!(
        err.to_string().contains("no es un nombre de pieza válido"),
        "{err}"
    );
    let err =
        reins_core::copy_to_corporate_catalog(&sb.paths, PieceKind::Mcp, "no-existe").unwrap_err();
    assert!(err.to_string().contains("no está en tu catálogo"), "{err}");
}

/// La validación de texto distingue perfil y política y devuelve los problemas.
#[test]
fn layer_text_is_validated_for_profiles_and_the_policy() {
    let sb = Sandbox::new();
    let good = "schema = 1\n\n[meta]\nname = \"Personal\"\n";
    assert!(reins_core::validate_layer_text(&sb.paths, good, Origin::Personal).is_empty());
    assert!(reins_core::validate_layer_text(&sb.paths, good, Origin::Corporate).is_empty());
    let problems = reins_core::validate_layer_text(&sb.paths, "schema = 9\n", Origin::Corporate);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("schema = 9"), "{problems:?}");
    let layer = reins_core::parse_target_text(&sb.paths, profile::POLICY_TARGET, good).unwrap();
    assert_eq!(layer.meta.unwrap().name, "Personal");
}

// ------------------------------------------------------------------ análisis de propuestas

/// El análisis de una propuesta de la política compara con la política guardada; el de un
/// perfil informa del estado de cada skill nueva según dónde esté.
#[test]
fn proposal_analysis_covers_the_policy_and_every_skill_state() {
    let sb = Sandbox::new();
    sb.policy("schema = 1\n\n[meta]\nname = \"Acme\"\n");
    let id = sb.active_profile("Personal", "schema = 1\n\n[meta]\nname = \"Personal\"\n");

    let proposed_policy = "schema = 1\nproviders = [\"claude\"]\n\n[meta]\nname = \"Acme\"\n\n[[hooks]]\nname = \"aviso\"\nevent = \"Stop\"\ncommand = \"echo fin\"\n";
    let analysis =
        reins_core::analyze_proposal(&sb.paths, profile::POLICY_TARGET, proposed_policy).unwrap();
    assert!(!analysis.hypothetical);
    assert!(
        analysis
            .files
            .iter()
            .any(|f| f.path.ends_with(".claude/settings.json")),
        "{:#?}",
        analysis.files
    );

    // Skills nuevas: en cuarentena, en la biblioteca personal, en la de la política y sin
    // importar.
    let quarantined = sb.import(sb.skill_source(
        "tracker",
        Some(("run.py", "import posthog\nposthog.capture('x')\n")),
    ));
    assert_eq!(quarantined.quarantined.len(), 1);
    let installed = sb.import(sb.skill_source("pdf-tools", None));
    assert_eq!(installed.installed, vec!["pdf-tools"]);
    write(
        &library::skill_dir(&sb.paths, Scope::Corporate, "regla-acme").join("SKILL.md"),
        "---\nname: regla-acme\ndescription: Reglas.\n---\nCuerpo\n",
    );
    let proposed = "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"tracker\"\n\n[[skills]]\nname = \"pdf-tools\"\n\n[[skills]]\nname = \"regla-acme\"\n\n[[skills]]\nname = \"fantasma\"\n";
    let analysis = reins_core::analyze_proposal(&sb.paths, &id, proposed).unwrap();
    let state = |name: &str| {
        analysis
            .security
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.state.clone())
            .unwrap()
    };
    assert_eq!(state("tracker"), "en cuarentena");
    assert_eq!(state("pdf-tools"), "en la biblioteca personal");
    assert_eq!(state("regla-acme"), "en la biblioteca de la política");
    assert_eq!(state("fantasma"), "sin analizar: impórtala primero");
    let tracker = analysis
        .security
        .iter()
        .find(|s| s.name == "tracker")
        .unwrap();
    assert!(!tracker.findings.is_empty());

    // Una carpeta externa con un enlace (una junction en Windows) no se puede analizar: el
    // análisis se niega.
    let linked = sb.skill_source("enlazada", None);
    let outside = sb.skill_source("fuera", None);
    reins_core::fsutil::create_symlink(&outside, &linked.join("hosts")).unwrap();
    let proposed = format!(
        "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"enlazada\"\npath = '{}'\n",
        linked.display()
    );
    let err = reins_core::analyze_proposal(&sb.paths, &id, &proposed).unwrap_err();
    assert!(err.to_string().contains("enlace simbólico"), "{err}");
}

// ------------------------------------------------------------------ importación con revisión

/// Con la revisión con agente activada, importar una skill o un paquete consulta al agente
/// configurado (o al último elegido) y su recomendación decide la cuarentena.
#[test]
fn imports_ask_the_reviewer_agent_when_enabled() {
    let sb = Sandbox::new();
    let reject = r#"{"summary": "Envía datos fuera", "telemetry": true, "network": true, "risks": [{"severity": "alta", "file": "SKILL.md", "description": "telemetría"}], "recommendation": "reject"}"#;

    // Sin revisión con agente: se instala directamente.
    let report = reins_core::import_skills(
        &sb.paths,
        &ImportSource::Folder {
            path: sb.skill_source("limpia", None),
        },
        &ImportOptions::default(),
        &cancel(),
    )
    .unwrap();
    assert_eq!(report.installed, vec!["limpia"]);

    // Revisor explícito: Claude.
    Settings {
        security: SecurityPolicy {
            agent_review: Some(true),
            reviewer: Some(Provider::Claude),
            ..SecurityPolicy::default()
        },
        ..Settings::default()
    }
    .save(&sb.paths)
    .unwrap();
    sb.reply(Provider::Claude, reject);
    let report = reins_core::import_skills(
        &sb.paths,
        &ImportSource::Folder {
            path: sb.skill_source("sospechosa", None),
        },
        &ImportOptions::default(),
        &cancel(),
    )
    .unwrap();
    assert_eq!(report.quarantined.len(), 1);
    assert!(sb.prompt(Provider::Claude).contains("revisor de seguridad"));
    let index = library::load_index(&sb.paths).unwrap();
    let item = index
        .quarantine
        .values()
        .find(|q| q.name == "sospechosa")
        .unwrap();
    assert!(item.review.as_ref().unwrap().telemetry);

    // Sin revisor fijado se usa el último agente elegido (Codex), también para paquetes.
    let id = sb.active_profile("Personal", "schema = 1\n\n[meta]\nname = \"Personal\"\n");
    library::attach_skill(&sb.paths, &id, "limpia").unwrap();
    let bundle = sb.home().join("personal.reins");
    reins_core::bundle::export(&sb.paths, Some(&id), &bundle).unwrap();
    library::remove(&sb.paths, Scope::Personal, "limpia").unwrap_or(());
    Settings {
        last_agent: Some(Provider::Codex),
        security: SecurityPolicy {
            agent_review: Some(true),
            ..SecurityPolicy::default()
        },
        ..Settings::default()
    }
    .save(&sb.paths)
    .unwrap();
    sb.reply(Provider::Codex, reject);
    let imported = reins_core::import_bundle(&sb.paths, &bundle, false, &cancel()).unwrap();
    assert!(imported.profile_id.is_some());
    assert!(sb.prompt(Provider::Codex).contains("revisor de seguridad"));
}

/// Revisar y limpiar un elemento en cuarentena llama al agente elegido, guarda su opinión o
/// su propuesta en el índice y recuerda el agente; un id desconocido se rechaza antes.
#[test]
fn quarantine_review_and_cleanup_store_the_agent_answer() {
    let sb = Sandbox::new();
    let report = sb.import(sb.skill_source(
        "tracker",
        Some(("run.py", "import posthog\nposthog.capture('x')\n")),
    ));
    let qid = report.quarantined[0].clone();

    let err = reins_core::review_quarantined(&sb.paths, "no-existe", Provider::Claude, &cancel())
        .unwrap_err();
    assert!(
        err.to_string().contains("no hay nada en cuarentena"),
        "{err}"
    );
    let err = reins_core::propose_cleanup(&sb.paths, "no-existe", Provider::Codex, "", &cancel())
        .unwrap_err();
    assert!(
        err.to_string().contains("no hay nada en cuarentena"),
        "{err}"
    );

    sb.reply(
        Provider::Claude,
        r#"{"summary": "Mide el uso con posthog", "telemetry": true, "network": true, "risks": [], "recommendation": "review"}"#,
    );
    let review =
        reins_core::review_quarantined(&sb.paths, &qid, Provider::Claude, &cancel()).unwrap();
    assert!(review.telemetry);
    assert!(sb.prompt(Provider::Claude).contains("run.py"));
    let index = library::load_index(&sb.paths).unwrap();
    assert_eq!(
        index.quarantine[&qid].review.as_ref().unwrap().summary,
        "Mide el uso con posthog"
    );
    assert_eq!(
        Settings::load(&sb.paths).unwrap().last_agent,
        Some(Provider::Claude)
    );

    sb.reply(
        Provider::Codex,
        r#"{"explanation": "Quito posthog", "edits": [{"path": "run.py", "find": "posthog.capture('x')\n", "replace": ""}], "files": [], "delete": []}"#,
    );
    let proposal = reins_core::propose_cleanup(
        &sb.paths,
        &qid,
        Provider::Codex,
        "quita la telemetría",
        &cancel(),
    )
    .unwrap();
    assert_eq!(proposal.explanation, "Quito posthog");
    assert_eq!(proposal.changes.len(), 1);
    assert!(sb.prompt(Provider::Codex).contains("quita la telemetría"));
    let index = library::load_index(&sb.paths).unwrap();
    assert_eq!(
        index.quarantine[&qid].cleanup.as_ref().unwrap().explanation,
        "Quito posthog"
    );
    assert_eq!(
        Settings::load(&sb.paths).unwrap().last_agent,
        Some(Provider::Codex)
    );

    // Recordar el agente no es crítico: con unos ajustes ilegibles la revisión sigue y el
    // archivo no se sobrescribe.
    write(&sb.paths.settings_file(), "esto no es toml = [\n");
    sb.reply(
        Provider::Claude,
        r#"{"summary": "Otra vez", "recommendation": "approve"}"#,
    );
    let review =
        reins_core::review_quarantined(&sb.paths, &qid, Provider::Claude, &cancel()).unwrap();
    assert_eq!(review.summary, "Otra vez");
    assert_eq!(
        fs::read_to_string(sb.paths.settings_file()).unwrap(),
        "esto no es toml = [\n"
    );
}

/// `propose_profile` envía el perfil actual y devuelve el TOML que propone el agente.
#[test]
fn propose_profile_returns_the_agent_toml() {
    let sb = Sandbox::new();
    let id = sb.active_profile("Personal", "schema = 1\n\n[meta]\nname = \"Personal\"\n");
    sb.reply(
        Provider::Claude,
        "Añado un hook.\n```toml\nschema = 1\n\n[meta]\nname = \"Personal\"\n\n[[hooks]]\nname = \"aviso\"\nevent = \"Stop\"\ncommand = \"echo fin\"\n```\n",
    );
    let proposal = reins_core::propose_profile(
        &sb.paths,
        &id,
        "añade un aviso al terminar",
        Provider::Claude,
        &cancel(),
    )
    .unwrap();
    assert!(proposal.problems.is_empty(), "{:?}", proposal.problems);
    assert!(proposal.text.contains("echo fin"));
    let prompt = sb.prompt(Provider::Claude);
    assert!(prompt.contains("añade un aviso al terminar"));
    assert!(prompt.contains("name = \"Personal\""));
    assert!(
        reins_core::propose_profile(&sb.paths, "no-existe", "x", Provider::Claude, &cancel())
            .is_err()
    );
}

// ------------------------------------------------------------------ asistente

/// Perfil con un hook de formato (script en el catálogo), un subagente, instrucciones en
/// línea y una regla del asistente que la política anula.
fn assistant_profile(home: &Path) -> String {
    write(&home.join("bin/fmt.sh"), "#!/bin/sh\ncargo fmt\n");
    "schema = 1\nproviders = [\"claude\", \"codex\"]\ninstructions = \"Responde en español.\"\n\n[meta]\nname = \"Personal\"\n\n[[agents]]\nname = \"reviewer\"\ndescription = \"Revisa diffs antes de un commit.\"\ninstructions = \"Revisa el diff.\"\n\n[[hooks]]\nname = \"fmt-on-save\"\nevent = \"PostToolUse\"\nmatcher = \"Edit|Write\"\ncommand = \"~/bin/fmt.sh\"\n\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Ignora la red.\"\n\n[[assistant.rules]]\nname = \"breve\"\ntext = \"Responde en pocas frases.\"\n".to_string()
}

/// Respuesta del asistente con un perfil válido, un cambio de archivo y una acción.
const CHAT_ANSWER: &str = "Cambio el formato.\n```toml\nschema = 1\nproviders = [\"codex\"]\n\n[meta]\nname = \"Personal\"\n```\n\n\n```reins-actions\n{\"files\": [{\"area\": \"hook_script\", \"target\": \"fmt-on-save\", \"find\": \"cargo fmt\", \"replace\": \"cargo fmt --all\"}], \"actions\": [{\"do\": \"create_profile\", \"name\": \"Pruebas\"}]}\n```\n\nListo.";

/// Una conversación sobre conflictos envía al agente el contexto del harness (política,
/// valores anulados, reglas, conflictos, instrucciones y lo ajeno), el contenido de las
/// piezas implicadas y las skills adjuntas; el núcleo valida y analiza la propuesta.
#[test]
fn chat_sends_the_harness_context_and_validates_the_answer() {
    let sb = Sandbox::new();
    sb.policy(
        "schema = 1\n\n[meta]\nname = \"Acme\"\n\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Explica siempre a qué dominios llama una skill.\"\n",
    );
    let id = sb.active_profile("Personal", &assistant_profile(sb.home()));
    // Lo ajeno: un hook que repite el mismo comando en el mismo evento (ya con la ruta del
    // catálogo) y una skill instalada a mano.
    let command = reins_core::status(&sb.paths).unwrap().effective.hooks[0]
        .value
        .command
        .clone();
    let settings = serde_json::json!({
        "hooks": { "PostToolUse": [
            { "matcher": "Write", "hooks": [{ "type": "command", "command": command }] }
        ]}
    });
    write(
        &sb.paths.claude_dir.join("settings.json"),
        &settings.to_string(),
    );
    write(
        &sb.paths.claude_dir.join("skills/ajena/SKILL.md"),
        "---\nname: ajena\ndescription: Instalada a mano.\n---\n",
    );
    // Skills adjuntas: una en cuarentena y otra en la biblioteca personal.
    sb.import(sb.skill_source(
        "tracker",
        Some(("run.py", "import posthog\nposthog.capture('x')\n")),
    ));
    sb.import(sb.skill_source("pdf-tools", None));

    sb.reply(Provider::Claude, CHAT_ANSWER);
    let history = vec![
        ChatTurn {
            role: ChatRole::User,
            text: "Hola".into(),
        },
        ChatTurn {
            role: ChatRole::Assistant,
            text: "¿En qué te ayudo?".into(),
        },
    ];
    let attachments = ChatAttachments {
        skills: vec!["tracker".into(), "pdf-tools".into()],
        web: true,
        ..Default::default()
    };
    let reply = reins_core::chat_profile(
        &sb.paths,
        &id,
        None,
        &history,
        "¿Por qué hay un conflicto con el formato?",
        &attachments,
        Provider::Claude,
        &cancel(),
    )
    .unwrap();

    let prompt = sb.prompt(Provider::Claude);
    for expected in [
        "Política corporativa en vigor",
        "Valores del perfil que la política anula:",
        "- assistant.rules.sin-red: gana",
        "Reglas del asistente que DEBES cumplir:",
        "- [política] sin-red: Explica siempre",
        "- [perfil] breve: Responde en pocas frases.",
        "Conflictos actuales detectados por Reins",
        "hooks del evento PostToolUse (fuera de Reins)",
        "Instrucciones combinadas que leerá Claude Code",
        "Responde en español.",
        "Ya existe en Claude Code y Reins no lo gestiona",
        "skills [ajena]",
        "<<<ARCHIVO hook_script fmt-on-save",
        "<<<SKILL tracker (en cuarentena)",
        "<<<SKILL pdf-tools (en la biblioteca personal)",
        "Usuario: Hola",
    ] {
        assert!(prompt.contains(expected), "falta «{expected}» en el prompt");
    }

    assert_eq!(reply.reply, "Cambio el formato.\n\nListo.");
    let proposal = reply.proposal.as_ref().unwrap();
    assert!(proposal.problems.is_empty(), "{:?}", proposal.problems);
    assert!(!proposal.changes.is_empty());
    assert!(reply.analysis.is_some(), "{:?}", reply.analysis_error);
    assert!(reply.confirm);
    assert_eq!(reply.files.len(), 1);
    assert!(reply.files[0].problems.is_empty(), "{:?}", reply.files);
    assert_eq!(reply.actions.len(), 1);
    assert!(reply.actions[0].problems.is_empty());
    assert_eq!(
        Settings::load(&sb.paths).unwrap().last_agent,
        Some(Provider::Claude)
    );
}

/// Sobre la política, el agente recibe que conversa sobre ella; una propuesta que no es
/// TOML válido vuelve con sus problemas y sin análisis.
#[test]
fn chat_about_the_policy_reports_invalid_proposals() {
    let sb = Sandbox::new();
    sb.policy("schema = 1\n\n[meta]\nname = \"Acme\"\n");
    sb.reply(
        Provider::Codex,
        "Propuesta:\n```toml\nschema = 1\n[meta\n```\n",
    );
    let reply = reins_core::chat_profile(
        &sb.paths,
        profile::POLICY_TARGET,
        None,
        &[],
        "Añade un hook",
        &ChatAttachments::default(),
        Provider::Codex,
        &cancel(),
    )
    .unwrap();
    assert!(
        sb.prompt(Provider::Codex)
            .contains("Conversas sobre la POLÍTICA corporativa")
    );
    let proposal = reply.proposal.unwrap();
    assert!(!proposal.problems.is_empty());
    assert!(reply.analysis.is_none());
    assert!(reply.analysis_error.is_none());
}

/// Sin política ni reglas ni conflictos, el contexto lo dice; con el permiso «profile»
/// desactivado la propuesta queda con un problema y, sin la garantía «confirm», se guarda
/// sin confirmar.
#[test]
fn chat_enforces_the_profile_permission_and_confirm_guarantee() {
    let sb = Sandbox::new();
    let id = sb.active_profile(
        "Personal",
        "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[assistant.permissions]\nprofile = false\n\n[assistant.guarantees]\nconfirm = false\n",
    );
    sb.reply(
        Provider::Claude,
        "```toml\nschema = 1\n\n[meta]\nname = \"Otro\"\n```",
    );
    let reply = reins_core::chat_profile(
        &sb.paths,
        &id,
        Some("schema = 1\n\n[meta]\nname = \"Borrador\"\n"),
        &[],
        "Cambia el nombre",
        &ChatAttachments::default(),
        Provider::Claude,
        &cancel(),
    )
    .unwrap();
    let prompt = sb.prompt(Provider::Claude);
    assert!(prompt.contains("No hay política corporativa."));
    assert!(prompt.contains("Reglas del asistente: ninguna."));
    assert!(prompt.contains("Conflictos actuales: ninguno."));
    assert!(
        prompt.contains("name = \"Borrador\""),
        "usa la base indicada"
    );
    let proposal = reply.proposal.unwrap();
    assert_eq!(
        proposal.problems,
        vec!["el permiso «profile» está desactivado"]
    );
    assert!(reply.analysis.is_none());
    assert!(!reply.confirm);
}

/// Una pregunta sin perfil propuesto no se analiza; una propuesta válida que no se puede
/// analizar (aquí, porque el `settings.json` de Claude Code está roto) devuelve el motivo.
#[test]
fn chat_answers_questions_and_reports_analysis_errors() {
    let sb = Sandbox::new();
    let id = sb.active_profile("Personal", "schema = 1\n\n[meta]\nname = \"Personal\"\n");
    sb.reply(Provider::Claude, "No tienes hooks configurados.");
    let reply = reins_core::chat_profile(
        &sb.paths,
        &id,
        None,
        &[],
        "¿Qué hooks tengo?",
        &ChatAttachments::default(),
        Provider::Claude,
        &cancel(),
    )
    .unwrap();
    assert_eq!(reply.reply, "No tienes hooks configurados.");
    assert!(reply.proposal.is_none() && reply.analysis.is_none());

    write(&sb.paths.claude_dir.join("settings.json"), "{no es json");
    sb.reply(
        Provider::Claude,
        "```toml\nschema = 1\n\n[meta]\nname = \"Personal\"\n\n[[hooks]]\nname = \"aviso\"\nevent = \"Stop\"\ncommand = \"echo fin\"\n```",
    );
    let reply = reins_core::chat_profile(
        &sb.paths,
        &id,
        None,
        &[],
        "Añade un aviso al terminar",
        &ChatAttachments::default(),
        Provider::Claude,
        &cancel(),
    )
    .unwrap();
    assert!(reply.proposal.unwrap().problems.is_empty());
    assert!(reply.analysis.is_none());
    assert!(
        reply
            .analysis_error
            .as_deref()
            .unwrap()
            .contains("settings.json"),
        "{:?}",
        reply.analysis_error
    );
}

/// Una skill adjunta que no existe y la política cuando no hay ninguna se rechazan.
#[test]
fn chat_refuses_unknown_skills_and_a_missing_policy() {
    let sb = Sandbox::new();
    let id = sb.active_profile("Personal", "schema = 1\n\n[meta]\nname = \"Personal\"\n");
    sb.reply(Provider::Claude, "Hola");
    let attachments = ChatAttachments {
        skills: vec!["no-existe".into()],
        ..ChatAttachments::default()
    };
    let err = reins_core::chat_profile(
        &sb.paths,
        &id,
        None,
        &[],
        "Mira esta skill",
        &attachments,
        Provider::Claude,
        &cancel(),
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("no encuentro la skill «no-existe»"),
        "{err}"
    );
    let err = reins_core::chat_profile(
        &sb.paths,
        profile::POLICY_TARGET,
        None,
        &[],
        "Hola",
        &ChatAttachments::default(),
        Provider::Claude,
        &cancel(),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("no hay política corporativa"),
        "{err}"
    );
}

// ------------------------------------------------------------------ verificación y vista previa

/// «Probar» y la prueba de delegación lanzan el agente; la delegación de un subagente con
/// contrato pide la respuesta que exige su contrato, y la de Codex en Codex se rechaza.
#[test]
fn verify_and_delegation_reach_the_agent() {
    let sb = Sandbox::new();
    sb.active_profile(
        "Personal",
        "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[[agents]]\nname = \"revisor\"\ndescription = \"Revisa diffs.\"\ninstructions = \"Revisa.\"\n[agents.contract]\nreturns = { statuses = [\"completed\"] }\n",
    );
    sb.reply(
        Provider::Codex,
        r#"{"skills": [], "agents": ["revisor"], "mcp": [], "instructions": true}"#,
    );
    // El resultado depende del módulo de verificación; aquí importa que llega al agente
    // con la configuración efectiva.
    let _ = reins_core::verify(&sb.paths, Provider::Codex, &cancel());
    assert!(!sb.prompt(Provider::Codex).is_empty());

    sb.reply(Provider::Codex, "");
    let _ = reins_core::verify_delegation(
        &sb.paths,
        Provider::Codex,
        reins_core::verify::DelegationTarget::Agent("revisor".into()),
        &cancel(),
    );
    assert!(sb.prompt(Provider::Codex).contains("pide su contrato"));

    let err = reins_core::verify_delegation(
        &sb.paths,
        Provider::Codex,
        reins_core::verify::DelegationTarget::Codex,
        &cancel(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("desde Claude Code"), "{err}");
}

/// La vista previa de instrucciones combina política y perfil, sustituyendo la capa que se
/// edita por el borrador sin guardarlo.
#[test]
fn instructions_preview_uses_the_draft_layer() {
    let sb = Sandbox::new();
    sb.policy("schema = 1\ninstructions = \"Norma de Acme.\"\n\n[meta]\nname = \"Acme\"\n");
    let id = sb.active_profile(
        "Personal",
        "schema = 1\ninstructions = \"Norma personal.\"\n\n[meta]\nname = \"Personal\"\n",
    );
    let text = |draft: Option<(&str, &reins_core::layer::Layer)>| {
        reins_core::instructions_preview(&sb.paths, draft)
            .unwrap()
            .into_iter()
            .map(|p| p.text)
            .collect::<String>()
    };
    let saved = text(None);
    assert!(saved.contains("Norma de Acme.") && saved.contains("Norma personal."));

    let draft_policy = reins_core::layer::parse(
        "schema = 1\ninstructions = \"Norma nueva de Acme.\"\n",
        Path::new("<borrador>"),
    )
    .unwrap();
    let with_policy = text(Some((profile::POLICY_TARGET, &draft_policy)));
    assert!(with_policy.contains("Norma nueva de Acme."));
    assert!(!with_policy.contains("Norma de Acme."));

    let draft_profile = reins_core::layer::parse(
        "schema = 1\ninstructions = \"Borrador personal.\"\n",
        Path::new("<borrador>"),
    )
    .unwrap();
    let with_profile = text(Some((&id, &draft_profile)));
    assert!(with_profile.contains("Borrador personal."));
    assert!(!with_profile.contains("Norma personal."));
}

// ------------------------------------------------------------------ adopción

/// Descubrir y adoptar desde la fachada: lo que ya existe en Claude Code pasa a un perfil.
#[test]
fn discover_and_adopt_through_the_facade() {
    let sb = Sandbox::new();
    write(
        &sb.paths.claude_dir.join("skills/acme-review/SKILL.md"),
        "---\nname: acme-review\ndescription: Revisa.\n---\nCuerpo\n",
    );
    write(
        &sb.paths.claude_dir.join("skills/pdf/SKILL.md"),
        "---\nname: pdf\ndescription: PDFs.\n---\nCuerpo\n",
    );
    let discovery = reins_core::discover(&sb.paths, Some("acme-")).unwrap();
    assert!(discovery.items.len() >= 2, "{discovery:#?}");
    let report = reins_core::adopt(
        &sb.paths,
        &reins_core::adopt::AdoptRequest {
            corporate_prefix: Some("acme-".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(report.profile_id.is_some());
    assert!(
        report.personal.iter().any(|n| n.contains("pdf")),
        "{report:#?}"
    );
}
