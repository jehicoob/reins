//! Pruebas de integración de la vista de pieza (`docs/spec/20-vista-pieza.md`, «Contrato con
//! el núcleo»): leer cada tipo de pieza desde un perfil o la política, guardar con
//! validación, detección de cambios, respaldo y versión de la política, y los cambios
//! «En este perfil» (`set_providers` y `set_model`).
//!
//! Cada prueba usa un directorio personal temporal y un `PATH` vacío: nunca toca la
//! configuración real ni lanza `claude` o `codex`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use reins_core::compose::{CompositionEdit, PieceKind, Source};
use reins_core::layer::{Effort, Provider};
use reins_core::piece::{FileFormat, PieceDoc, PieceUsage, PieceWrite};
use reins_core::{
    Paths, corporate, edit_composition, history, library, piece_fields, profile, read_piece,
    save_piece,
};

fn sandbox() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
    (dir, paths)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const CLAUDE_MD: &str =
    "---\nname: reviewer\ndescription: Revisa diffs.\nmodel: sonnet\n---\n\nRevisa con cuidado.\n";

/// Catálogo personal con una pieza de cada tipo y dos perfiles que la usan.
fn personal(paths: &Paths) -> String {
    let catalog = profile::personal_catalog(paths);
    write(
        &catalog.agent_dir("reviewer").join("agent.toml"),
        "description = \"Revisa diffs.\"\ninstructions = \"Revisa.\"\n",
    );
    write(
        &catalog.native_file("reviewer", Provider::Claude),
        CLAUDE_MD,
    );
    write(
        &catalog.agent_dir("plain").join("agent.toml"),
        "# Sin archivos nativos\ndescription = \"Simple.\"\ninstructions = \"Hazlo.\"\n",
    );
    write(
        &catalog.skill_dir("pdf").join("SKILL.md"),
        "---\nname: pdf\ndescription: Lee PDFs.\n---\n\n# PDF\n",
    );
    write(&catalog.skill_dir("pdf").join("ref/notas.md"), "Notas\n");
    fs::write(
        catalog.skill_dir("pdf").join("logo.bin"),
        [0xff, 0xfe, 0x00],
    )
    .unwrap();
    write(
        &catalog.mcp_file("docs"),
        "type = \"http\"\nurl = \"https://docs.example/mcp\"\n",
    );
    write(
        &catalog.hook_dir("fmt").join("hook.toml"),
        "event = \"PostToolUse\"\ncommand = \"{dir}/fmt.sh --quiet\"\n",
    );
    write(
        &catalog.hook_dir("fmt").join("fmt.sh"),
        "#!/bin/sh\necho fmt\n",
    );
    write(&catalog.instructions_file("base"), "# Contrato\n");

    let id = profile::create(paths, "Personal", None).unwrap();
    profile::save_text(
        paths,
        &id,
        r#"schema = 2
providers = ["claude", "codex"]

[meta]
name = "Personal"

[orchestrator]
instructions = ["base"]
skills = ["pdf"]
mcp = [{ name = "docs", providers = ["claude"] }]
hooks = ["fmt"]

[agents.reviewer]

[agents.plain]
skills = ["pdf"]
"#,
    )
    .unwrap();
    let other = profile::create(paths, "Trabajo", None).unwrap();
    profile::save_text(
        paths,
        &other,
        "schema = 2\n[meta]\nname = \"Trabajo\"\n[agents.reviewer]\n",
    )
    .unwrap();
    id
}

fn file<'a>(doc: &'a PieceDoc, id: &str) -> &'a reins_core::piece::PieceFile {
    doc.files
        .iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("falta {id}: {doc:#?}"))
}

#[test]
fn read_piece_lists_files_usage_and_other_profiles() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);

    let doc = read_piece(&paths, &id, PieceKind::Agent, "reviewer").unwrap();
    assert_eq!(doc.source, Source::Own);
    assert!(doc.editable && doc.readonly_reason.is_none());
    let ids: Vec<&str> = doc.files.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["claude", "agent"], "el nativo principal primero");
    let claude = file(&doc, "claude");
    assert_eq!(claude.format, FileFormat::Frontmatter);
    assert_eq!(claude.text, CLAUDE_MD);
    assert_eq!(
        claude.hash,
        reins_core::fsutil::sha256_hex(CLAUDE_MD.as_bytes())
    );
    assert!(
        claude.literal,
        "sin conexiones, Claude Code lo recibe tal cual"
    );
    let agent = file(&doc, "agent");
    assert_eq!(agent.body_key.as_deref(), Some("instructions"));
    assert!(!agent.literal);
    assert_eq!(doc.used_by, ["Trabajo"]);
    assert!(!doc.model_override.claude, "tiene claude.md");
    assert!(doc.model_override.codex);
    assert!(matches!(doc.usage, Some(PieceUsage::Agent(_))));
    let json = serde_json::to_value(&doc).unwrap();
    assert_eq!(json["kind"], "agent");
    assert_eq!(json["source"], "own");
    assert_eq!(json["files"][0]["format"], "frontmatter");
    assert_eq!(json["model_override"]["claude"], false);

    // Con una skill conectada, Claude Code ya no recibe el archivo tal cual.
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::Connect {
            kind: PieceKind::Skill,
            name: "pdf".into(),
            to: Some("reviewer".into()),
            exclusive: false,
            codex: None,
            corporate: false,
        },
    )
    .unwrap();
    let doc = read_piece(&paths, &id, PieceKind::Agent, "reviewer").unwrap();
    assert!(!file(&doc, "claude").literal);

    let doc = read_piece(&paths, &id, PieceKind::Agent, "plain").unwrap();
    assert_eq!(doc.files.len(), 1);
    assert!(doc.model_override.claude && doc.model_override.codex);
    assert!(doc.used_by.is_empty());

    let doc = read_piece(&paths, &id, PieceKind::Skill, "pdf").unwrap();
    let ids: Vec<&str> = doc.files.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["skill", "ref/notas.md"], "los binarios no se listan");
    assert!(file(&doc, "skill").editable && file(&doc, "skill").literal);
    let extra = file(&doc, "ref/notas.md");
    assert!(!extra.editable && extra.format == FileFormat::Text);
    let Some(PieceUsage::Connection(usage)) = &doc.usage else {
        panic!("{doc:#?}");
    };
    assert!(usage.orchestrator);
    assert_eq!(usage.agents, ["plain", "reviewer"]);
    assert!(!doc.model_override.claude && !doc.model_override.codex);

    let doc = read_piece(&paths, &id, PieceKind::Mcp, "docs").unwrap();
    assert_eq!(file(&doc, "mcp").label, "docs.toml");
    let Some(PieceUsage::Connection(usage)) = &doc.usage else {
        panic!("{doc:#?}");
    };
    assert_eq!(usage.providers, [Provider::Claude]);
    assert!(usage.agents.is_empty());

    let doc = read_piece(&paths, &id, PieceKind::Hook, "fmt").unwrap();
    let ids: Vec<&str> = doc.files.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["hook", "script"]);
    assert_eq!(file(&doc, "script").format, FileFormat::Script);
    assert_eq!(file(&doc, "script").label, "fmt.sh");

    let doc = read_piece(&paths, &id, PieceKind::Instructions, "base").unwrap();
    assert_eq!(file(&doc, "instructions").format, FileFormat::Markdown);
    let Some(PieceUsage::Connection(usage)) = &doc.usage else {
        panic!("{doc:#?}");
    };
    assert_eq!(usage.position, Some(0));

    // Un perfil que no la usa: sin uso.
    let doc = read_piece(&paths, "trabajo", PieceKind::Mcp, "docs").unwrap();
    assert!(doc.usage.is_none());
    assert_eq!(doc.used_by, ["Personal"]);

    // Errores: nombre inválido, perfil que no existe, pieza que no está, destino inválido.
    for (target, name) in [
        (id.as_str(), "No Vale"),
        ("no-existe", "pdf"),
        (id.as_str(), "falta"),
        ("../x", "pdf"),
        ("", "pdf"),
    ] {
        assert!(read_piece(&paths, target, PieceKind::Skill, name).is_err());
    }
}

#[test]
fn save_piece_validates_detects_changes_and_backs_up() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    let doc = read_piece(&paths, &id, PieceKind::Agent, "reviewer").unwrap();
    let claude = file(&doc, "claude").clone();
    let new_text = reins_core::patch_piece_text(
        FileFormat::Frontmatter,
        None,
        &claude.text,
        "description",
        Some(&reins_core::piece::FieldValue::Text(
            "Revisa: diffs y PR".into(),
        )),
    )
    .unwrap();
    let write = |text: &str, hash: &str| PieceWrite {
        id: "claude".into(),
        text: text.into(),
        expected_hash: hash.into(),
    };

    // Inválido: cambia el nombre o rompe la cabecera.
    let renamed = new_text.replace("name: reviewer", "name: otro");
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[write(&renamed, &claude.hash)],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("debe seguir siendo «reviewer»"), "{err}");
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[write("sin cabecera", &claude.hash)],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("línea 1"), "{err}");
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[PieceWrite {
            id: "codex".into(),
            text: String::new(),
            expected_hash: String::new(),
        }],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("no es un archivo de «reviewer»"), "{err}");
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[
            write(&new_text, &claude.hash),
            write(&new_text, &claude.hash),
        ],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("dos veces"), "{err}");
    assert_eq!(fs::read_to_string(&claude.path).unwrap(), CLAUDE_MD);

    // Cambió en disco mientras se editaba: no escribe nada sin `force`.
    let outside = CLAUDE_MD.replace("Revisa con cuidado.", "Editado fuera.");
    fs::write(&claude.path, &outside).unwrap();
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[write(&new_text, &claude.hash)],
        &[],
        false,
    )
    .unwrap();
    assert!(!outcome.saved && outcome.backup.is_none());
    assert_eq!(outcome.changed, ["claude"]);
    assert_eq!(fs::read_to_string(&claude.path).unwrap(), outside);

    // «Guardar encima»: escribe y respalda lo que había en disco.
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[write(&new_text, &claude.hash)],
        &[],
        true,
    )
    .unwrap();
    assert!(outcome.saved && !outcome.policy_archived);
    assert_eq!(outcome.changed, ["claude"]);
    assert_eq!(fs::read_to_string(&claude.path).unwrap(), new_text);
    let backup = outcome.backup.unwrap();
    assert!(backup.starts_with(paths.backups_dir()));
    assert!(
        backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("piece-")
    );
    assert_eq!(
        fs::read_to_string(backup.join("agents/reviewer/claude.md")).unwrap(),
        outside
    );
    let report = piece_fields(FileFormat::Frontmatter, None, &new_text);
    assert_eq!(report.values["description"], "Revisa: diffs y PR");

    // Mismo texto: nada que sobrescribir, sin respaldo.
    let hash = reins_core::fsutil::sha256_hex(new_text.as_bytes());
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "reviewer",
        &[write(&new_text, &hash)],
        &[],
        false,
    )
    .unwrap();
    assert!(outcome.saved && outcome.backup.is_none() && outcome.changed.is_empty());

    // agent.toml, MCP, hook e instrucciones con sus reglas.
    let doc = read_piece(&paths, &id, PieceKind::Agent, "plain").unwrap();
    let agent = file(&doc, "agent");
    let body = reins_core::set_piece_body(
        FileFormat::Toml,
        Some("instructions"),
        &agent.text,
        "Hazlo bien.\nY rápido.\n",
    )
    .unwrap();
    assert!(body.starts_with("# Sin archivos nativos\n"), "{body}");
    let save = |kind: PieceKind, name: &str, id: &str, text: &str, hash: &str| {
        save_piece(
            &paths,
            "personal",
            kind,
            name,
            &[PieceWrite {
                id: id.into(),
                text: text.into(),
                expected_hash: hash.into(),
            }],
            &[],
            false,
        )
    };
    assert!(
        save(PieceKind::Agent, "plain", "agent", &body, &agent.hash)
            .unwrap()
            .saved
    );
    let loaded = profile::personal_catalog(&paths)
        .load_agent("plain")
        .unwrap();
    assert_eq!(loaded.instructions, "Hazlo bien.\nY rápido.\n");
    let err = save(PieceKind::Agent, "plain", "agent", "name = \"x\"\n", "")
        .unwrap_err()
        .to_string();
    assert!(err.contains("no debe declarar `name`"), "{err}");

    let doc = read_piece(&paths, &id, PieceKind::Mcp, "docs").unwrap();
    let err = save(
        PieceKind::Mcp,
        "docs",
        "mcp",
        "type = \"nada\"\n",
        &file(&doc, "mcp").hash,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("no es una pieza válida"), "{err}");

    let doc = read_piece(&paths, &id, PieceKind::Hook, "fmt").unwrap();
    let err = save(
        PieceKind::Hook,
        "fmt",
        "hook",
        "event = 1\n",
        &file(&doc, "hook").hash,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("hook.toml"), "{err}");
    let script = file(&doc, "script");
    assert!(
        save(
            PieceKind::Hook,
            "fmt",
            "script",
            "#!/bin/sh\necho otro\n",
            &script.hash
        )
        .unwrap()
        .saved
    );
    assert_eq!(
        fs::read_to_string(&script.path).unwrap(),
        "#!/bin/sh\necho otro\n"
    );

    let doc = read_piece(&paths, &id, PieceKind::Instructions, "base").unwrap();
    let instructions = file(&doc, "instructions");
    assert!(
        save(
            PieceKind::Instructions,
            "base",
            "instructions",
            "# Otro\n",
            &instructions.hash
        )
        .unwrap()
        .saved
    );
}

#[test]
fn skills_refresh_the_library_and_check_their_manifest() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    // La skill entra en la biblioteca para comprobar que se actualiza su índice.
    let source = paths.home.join("origen/informe");
    write(
        &source.join("SKILL.md"),
        "---\nname: informe\ndescription: Informes.\n---\n",
    );
    library::import(
        &paths,
        &library::ImportSource::Folder { path: source },
        &library::ImportOptions::default(),
        &reins_core::settings::EffectiveSecurity::default(),
        None,
    )
    .unwrap();
    let doc = read_piece(&paths, &id, PieceKind::Skill, "informe").unwrap();
    let skill = file(&doc, "skill");
    let next = reins_core::patch_piece_text(
        FileFormat::Frontmatter,
        None,
        &skill.text,
        "description",
        Some(&reins_core::piece::FieldValue::Text(
            "Informes mejores.".into(),
        )),
    )
    .unwrap();
    let save = |text: &str, id: &str| {
        save_piece(
            &paths,
            "personal",
            PieceKind::Skill,
            "informe",
            &[PieceWrite {
                id: id.into(),
                text: text.into(),
                expected_hash: skill.hash.clone(),
            }],
            &[],
            false,
        )
    };
    assert!(save(&next, "skill").unwrap().saved);
    let index = library::load_index(&paths).unwrap();
    let entry = index.skills.values().find(|s| s.name == "informe").unwrap();
    assert_eq!(entry.description, "Informes mejores.");
    assert!(entry.modified);

    let long = format!(
        "---\nname: informe\ndescription: {}\n---\n",
        "x".repeat(1025)
    );
    let err = save(&long, "skill").unwrap_err().to_string();
    assert!(err.contains("1024"), "{err}");
    let err = save("---\nname: otra\ndescription: x\n---\n", "skill")
        .unwrap_err()
        .to_string();
    assert!(err.contains("debe seguir siendo «informe»"), "{err}");
    // Los demás archivos de una skill son de solo lectura.
    let doc = read_piece(&paths, &id, PieceKind::Skill, "pdf").unwrap();
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Skill,
        "pdf",
        &[PieceWrite {
            id: "ref/notas.md".into(),
            text: "x".into(),
            expected_hash: file(&doc, "ref/notas.md").hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("solo lectura"), "{err}");
}

#[test]
fn corporate_pieces_are_read_only_in_profiles_and_versioned_in_the_policy() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    corporate::create(&paths, "Acme").unwrap();
    let corp = profile::corporate_catalog(&paths);
    write(
        &corp.agent_dir("security").join("agent.toml"),
        "description = \"Audita.\"\ninstructions = \"Audita.\"\n",
    );
    write(
        &corp.native_file("security", Provider::Codex),
        "name = \"security\"\ndescription = \"Audita.\"\ndeveloper_instructions = \"Audita.\"\n",
    );
    write(&corp.instructions_file("solo-corp"), "# Corporativo\n");
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::Connect {
            kind: PieceKind::Agent,
            name: "security".into(),
            to: None,
            exclusive: false,
            codex: None,
            corporate: true,
        },
    )
    .unwrap();

    let doc = read_piece(&paths, &id, PieceKind::Agent, "security").unwrap();
    assert_eq!(doc.source, Source::Corporate);
    assert!(!doc.editable);
    let reason = doc.readonly_reason.clone().unwrap();
    assert!(reason.contains("«Acme»"), "{reason}");
    assert!(doc.files.iter().all(|f| !f.editable));
    assert_eq!(doc.files[0].id, "codex");
    assert!(doc.model_override.claude && !doc.model_override.codex);
    assert!(!doc.personal_version, "aún no hay versión personal");
    // Con una versión personal del mismo nombre, se avisa de que no se usa.
    write(
        &profile::personal_catalog(&paths)
            .agent_dir("security")
            .join("agent.toml"),
        "description = \"Mía.\"\ninstructions = \"Mía.\"\n",
    );
    let again = read_piece(&paths, &id, PieceKind::Agent, "security").unwrap();
    assert!(again.personal_version);
    let codex = file(&doc, "codex").clone();
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "security",
        &[PieceWrite {
            id: "codex".into(),
            text: codex.text.clone(),
            expected_hash: codex.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("solo lectura"), "{err}");
    // Solo en el corporativo y sin referencia: también de solo lectura.
    let doc = read_piece(&paths, &id, PieceKind::Instructions, "solo-corp").unwrap();
    assert_eq!(doc.source, Source::Corporate);
    assert!(!doc.editable && doc.usage.is_none());

    // En la política es editable; guardar archiva una versión.
    let doc = read_piece(&paths, "@policy", PieceKind::Agent, "security").unwrap();
    assert!(doc.editable && doc.readonly_reason.is_none());
    assert_eq!(doc.used_by, ["Personal"]);
    assert!(doc.usage.is_none(), "la política no lo usa todavía");
    let report = piece_fields(
        FileFormat::Toml,
        Some("developer_instructions"),
        &codex.text,
    );
    assert_eq!(report.body, "Audita.");
    let next = reins_core::set_piece_body(
        FileFormat::Toml,
        Some("developer_instructions"),
        &codex.text,
        "Audita todo.\nSin excepciones.\n",
    )
    .unwrap();
    let invalid = save_piece(
        &paths,
        "@policy",
        PieceKind::Agent,
        "security",
        &[PieceWrite {
            id: "codex".into(),
            text: "name = \"otro\"\n".into(),
            expected_hash: codex.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(
        invalid.contains("debe seguir siendo «security»"),
        "{invalid}"
    );
    let invalid = save_piece(
        &paths,
        "@policy",
        PieceKind::Agent,
        "security",
        &[PieceWrite {
            id: "codex".into(),
            text: "= roto".into(),
            expected_hash: codex.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(invalid.contains("codex.toml"), "{invalid}");
    let before = history::list(&paths).unwrap().len();
    let outcome = save_piece(
        &paths,
        "@policy",
        PieceKind::Agent,
        "security",
        &[PieceWrite {
            id: "codex".into(),
            text: next.clone(),
            expected_hash: codex.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap();
    assert!(outcome.saved && outcome.policy_archived);
    // El estado anterior (con las piezas copiadas a mano) se archiva antes que el nuevo.
    let versions = history::list(&paths).unwrap();
    assert_eq!(versions.len(), before + 2);
    assert_eq!(versions[0].reason, history::Reason::Save);
    assert_eq!(versions[0].source.as_deref(), Some("vista de pieza"));
    assert_eq!(fs::read_to_string(&codex.path).unwrap(), next);

    // Sin corporativo activo, la política no tiene catálogo.
    corporate::activate(&paths, None).unwrap();
    assert!(read_piece(&paths, "@policy", PieceKind::Agent, "security").is_err());
}

#[test]
fn set_providers_and_set_model_edit_this_profile_only() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    let text = || profile::load_text(&paths, &id).unwrap();

    edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetProviders {
            kind: PieceKind::Skill,
            name: "pdf".into(),
            providers: Some(vec![Provider::Codex]),
        },
    )
    .unwrap();
    let doc = read_piece(&paths, &id, PieceKind::Skill, "pdf").unwrap();
    let Some(PieceUsage::Connection(usage)) = &doc.usage else {
        panic!("{doc:#?}");
    };
    assert_eq!(usage.providers, [Provider::Codex]);
    let layer = profile::load(&paths, &id).unwrap();
    assert_eq!(layer.skills[0].providers, [Provider::Codex]);

    edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetProviders {
            kind: PieceKind::Agent,
            name: "plain".into(),
            providers: Some(vec![Provider::Claude]),
        },
    )
    .unwrap();
    assert!(text().contains("providers = [\"claude\"]"), "{}", text());
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetProviders {
            kind: PieceKind::Mcp,
            name: "docs".into(),
            providers: None,
        },
    )
    .unwrap();
    let layer = profile::load(&paths, &id).unwrap();
    assert!(layer.mcp[0].providers.is_empty(), "null: todos");

    // set_model: sin archivo nativo para Codex, el perfil sustituye el modelo.
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetModel {
            name: "reviewer".into(),
            provider: Provider::Codex,
            model: Some("o3".into()),
            effort: Some(Effort::High),
        },
    )
    .unwrap();
    let layer = profile::load(&paths, &id).unwrap();
    let reviewer = layer.agents.iter().find(|a| a.name == "reviewer").unwrap();
    assert_eq!(
        reviewer.models[&Provider::Codex].model.as_deref(),
        Some("o3")
    );
    // Con claude.md se niega: el archivo se instala tal cual.
    let err = edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetModel {
            name: "reviewer".into(),
            provider: Provider::Claude,
            model: Some("opus".into()),
            effort: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("archivo nativo para Claude Code"), "{err}");
    // Quitar la sustitución siempre se puede.
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::SetModel {
            name: "reviewer".into(),
            provider: Provider::Codex,
            model: None,
            effort: None,
        },
    )
    .unwrap();
    assert!(!text().contains("o3"), "{}", text());

    // Un subagente corporativo con codex.toml también se niega.
    corporate::create(&paths, "Acme").unwrap();
    let corp = profile::corporate_catalog(&paths);
    write(
        &corp.agent_dir("security").join("agent.toml"),
        "description = \"Audita.\"\ninstructions = \"Audita.\"\n",
    );
    write(
        &corp.native_file("security", Provider::Codex),
        "name = \"security\"\n",
    );
    edit_composition(
        &paths,
        &id,
        &CompositionEdit::Connect {
            kind: PieceKind::Agent,
            name: "security".into(),
            to: None,
            exclusive: false,
            codex: None,
            corporate: true,
        },
    )
    .unwrap();
    let native = CompositionEdit::SetModel {
        name: "security".into(),
        provider: Provider::Codex,
        model: Some("o3".into()),
        effort: None,
    };
    assert!(edit_composition(&paths, &id, &native).is_err());
    assert!(edit_composition(&paths, "@policy", &native).is_err());

    // Errores de la composición.
    for edit in [
        CompositionEdit::SetProviders {
            kind: PieceKind::Instructions,
            name: "base".into(),
            providers: None,
        },
        CompositionEdit::SetProviders {
            kind: PieceKind::Skill,
            name: "pdf".into(),
            providers: Some(Vec::new()),
        },
        CompositionEdit::SetProviders {
            kind: PieceKind::Hook,
            name: "no-esta".into(),
            providers: None,
        },
        CompositionEdit::SetProviders {
            kind: PieceKind::Agent,
            name: "no-esta".into(),
            providers: None,
        },
        CompositionEdit::SetModel {
            name: "no-esta".into(),
            provider: Provider::Codex,
            model: Some("x".into()),
            effort: None,
        },
    ] {
        assert!(edit_composition(&paths, &id, &edit).is_err(), "{edit:?}");
    }

    // JSON tal como lo manda la interfaz.
    let edit: CompositionEdit = serde_json::from_value(serde_json::json!({
        "op": "set_model", "name": "plain", "provider": "claude", "model": "opus", "effort": "max"
    }))
    .unwrap();
    edit_composition(&paths, &id, &edit).unwrap();
    let edit: CompositionEdit = serde_json::from_value(serde_json::json!({
        "op": "set_providers", "kind": "hook", "name": "fmt", "providers": null
    }))
    .unwrap();
    edit_composition(&paths, &id, &edit).unwrap();
    assert!(text().contains("effort = \"max\""), "{}", text());
}

/// «En este perfil» se guarda en la misma operación que el archivo: o todo o nada.
#[test]
fn save_piece_writes_file_and_profile_changes_together() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    let doc = read_piece(&paths, &id, PieceKind::Agent, "plain").unwrap();
    let agent = file(&doc, "agent");
    let new_text = agent.text.replace("Hazlo.", "Hazlo bien.");
    let writes = [PieceWrite {
        id: "agent".into(),
        text: new_text.clone(),
        expected_hash: agent.hash.clone(),
    }];

    // Un cambio de perfil inválido se rechaza antes de escribir: el archivo no cambia.
    let invalid = CompositionEdit::SetProviders {
        kind: PieceKind::Agent,
        name: "plain".into(),
        providers: Some(Vec::new()),
    };
    assert!(
        save_piece(
            &paths,
            &id,
            PieceKind::Agent,
            "plain",
            &writes,
            &[invalid],
            false
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&agent.path).unwrap(), agent.text);

    // Válido: archivo y composición quedan guardados juntos.
    let edit = CompositionEdit::SetProviders {
        kind: PieceKind::Agent,
        name: "plain".into(),
        providers: Some(vec![Provider::Claude]),
    };
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Agent,
        "plain",
        &writes,
        std::slice::from_ref(&edit),
        false,
    )
    .unwrap();
    assert!(outcome.saved && outcome.backup.is_some());
    assert_eq!(fs::read_to_string(&agent.path).unwrap(), new_text);
    let profile_text = profile::load_text(&paths, &id).unwrap();
    assert!(
        profile_text.contains("providers = [\"claude\"]"),
        "{profile_text}"
    );

    // Solo cambios de perfil, sin archivos: también se guardan.
    let all = CompositionEdit::SetProviders {
        kind: PieceKind::Agent,
        name: "plain".into(),
        providers: None,
    };
    let outcome = save_piece(&paths, &id, PieceKind::Agent, "plain", &[], &[all], false).unwrap();
    assert!(outcome.saved && outcome.backup.is_none());
    let table: toml::Table = profile::load_text(&paths, &id).unwrap().parse().unwrap();
    let plain = &table["agents"]["plain"];
    assert!(plain.get("providers").is_none(), "{plain}");
}

// ------------------------------------------------------------------ seguridad (revisión 2026-12-02)

/// Un hook cuyo comando apunta fuera de su carpeta (`{dir}/../`, o un enlace) no expone ese
/// archivo como «script» ni permite guardarlo.
#[test]
fn hook_scripts_outside_their_folder_are_not_exposed_or_saved() {
    let (dir, paths) = sandbox();
    let id = personal(&paths);
    let catalog = profile::personal_catalog(&paths);
    let outside = dir.path().join("secreto.txt");
    write(&outside, "no tocar\n");
    let hook_dir = catalog.hook_dir("fmt");
    // Comando con `..` que llega a un archivo de fuera del catálogo.
    let levels = hook_dir
        .strip_prefix(dir.path())
        .unwrap()
        .components()
        .count();
    let up = "../".repeat(levels);
    write(
        &hook_dir.join("hook.toml"),
        &format!("event = \"Stop\"\ncommand = \"bash {{dir}}/{up}secreto.txt\"\n"),
    );
    let doc = read_piece(&paths, &id, PieceKind::Hook, "fmt").unwrap();
    assert!(doc.files.iter().all(|f| f.id != "script"), "{doc:#?}");
    let err = save_piece(
        &paths,
        &id,
        PieceKind::Hook,
        "fmt",
        &[PieceWrite {
            id: "script".into(),
            text: "pisado\n".into(),
            expected_hash: String::new(),
        }],
        &[],
        true,
    )
    .unwrap_err();
    assert!(err.to_string().contains("no es un archivo"), "{err}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "no tocar\n");

    // Un enlace dentro de la carpeta del hook que apunta fuera tampoco cuenta (enlace de
    // archivo: solo en Unix, en Windows exige privilegios).
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, hook_dir.join("enlace.sh")).unwrap();
        write(
            &hook_dir.join("hook.toml"),
            "event = \"Stop\"\ncommand = \"bash {dir}/enlace.sh\"\n",
        );
        let doc = read_piece(&paths, &id, PieceKind::Hook, "fmt").unwrap();
        assert!(doc.files.iter().all(|f| f.id != "script"), "{doc:#?}");
    }
}

/// Lo que los clientes ya usan desde el catálogo se marca «en vivo» y el guardado lo dice.
#[test]
fn files_used_directly_by_clients_are_marked_live() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    let catalog = profile::personal_catalog(&paths);
    // Skill enlazada (junction en Windows) y bloque de instrucciones importado en Claude Code
    // (con barras normales en Windows, como lo escribe Reins).
    reins_core::fsutil::create_symlink(
        &catalog.skill_dir("pdf"),
        &paths.claude_dir.join("skills").join("pdf"),
    )
    .unwrap();
    let import = catalog.instructions_file("base").display().to_string();
    let import = if cfg!(windows) {
        import.replace('\\', "/")
    } else {
        import
    };
    write(&paths.claude_dir.join("CLAUDE.md"), &format!("@{import}\n"));
    // Hook instalado que ejecuta el script del catálogo.
    let script = catalog.hook_dir("fmt").join("fmt.sh");
    write(
        &paths.claude_dir.join("settings.json"),
        // JSON real: en Windows la ruta queda escapada (`C:\\Users\\…`).
        &serde_json::json!({"hooks": {"command": format!("{} --quiet", script.display())}})
            .to_string(),
    );

    let skill = read_piece(&paths, &id, PieceKind::Skill, "pdf").unwrap();
    assert!(file(&skill, "skill").live);
    let base = read_piece(&paths, &id, PieceKind::Instructions, "base").unwrap();
    assert!(file(&base, "instructions").live);
    let hook = read_piece(&paths, &id, PieceKind::Hook, "fmt").unwrap();
    assert!(file(&hook, "script").live);
    assert!(!file(&hook, "hook").live, "hook.toml se traduce al aplicar");
    let agent = read_piece(&paths, &id, PieceKind::Agent, "reviewer").unwrap();
    assert!(agent.files.iter().all(|f| !f.live));

    let skill_md = file(&skill, "skill");
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Skill,
        "pdf",
        &[PieceWrite {
            id: "skill".into(),
            text: skill_md.text.replace("# PDF", "# PDF v2"),
            expected_hash: skill_md.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap();
    assert!(outcome.saved && outcome.live);
}

/// Un guardado rechazado no deja efectos: ni copias al catálogo corporativo ni cambios.
#[test]
fn rejected_saves_leave_no_side_effects() {
    let (_dir, paths) = sandbox();
    personal(&paths);
    corporate::create(&paths, "Acme").unwrap();
    profile::save_policy_text(&paths, "schema = 1\n\n[meta]\nname = \"Acme\"\n").unwrap();
    let corp = profile::corporate_catalog(&paths);
    write(&corp.instructions_file("acme"), "# Acme\n");
    profile::save_policy_text(
        &paths,
        "schema = 2\n[meta]\nname = \"Acme\"\n[orchestrator]\ninstructions = [\"acme\"]\n",
    )
    .unwrap();
    let doc = read_piece(
        &paths,
        profile::POLICY_TARGET,
        PieceKind::Instructions,
        "acme",
    )
    .unwrap();
    // El archivo no es válido para su id (un id ajeno) y la composición conectaría una pieza
    // personal: nada debe copiarse al catálogo corporativo.
    let connect = CompositionEdit::Connect {
        kind: PieceKind::Agent,
        name: "plain".into(),
        to: None,
        exclusive: false,
        codex: None,
        corporate: false,
    };
    let err = save_piece(
        &paths,
        profile::POLICY_TARGET,
        PieceKind::Instructions,
        "acme",
        &[PieceWrite {
            id: "ajeno".into(),
            text: "x".into(),
            expected_hash: file(&doc, "instructions").hash.clone(),
        }],
        &[connect],
        false,
    )
    .unwrap_err();
    assert!(err.to_string().contains("no es un archivo"), "{err}");
    assert!(
        !corp.agent_dir("plain").exists(),
        "sin copias si se rechaza"
    );
}

/// Los respaldos son privados y se conservan los 20 más recientes.
#[test]
fn piece_backups_are_private_and_pruned() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    fs::create_dir_all(paths.backups_dir()).unwrap();
    for n in 0..22 {
        fs::create_dir_all(paths.backups_dir().join(format!("piece-viejo-{n:02}"))).unwrap();
    }
    let doc = read_piece(&paths, &id, PieceKind::Instructions, "base").unwrap();
    let base = file(&doc, "instructions");
    let outcome = save_piece(
        &paths,
        &id,
        PieceKind::Instructions,
        "base",
        &[PieceWrite {
            id: "instructions".into(),
            text: "# Contrato v2\n".into(),
            expected_hash: base.hash.clone(),
        }],
        &[],
        false,
    )
    .unwrap();
    let backup = outcome.backup.unwrap();
    let saved = backup.join("instructions/base.md");
    // Los permisos 0700/0600 solo existen en Unix; en Windows se omiten sin fallar.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&paths.backups_dir()), 0o700);
        assert_eq!(mode(&backup), 0o700);
        assert_eq!(mode(&saved), 0o600);
    }
    assert_eq!(fs::read_to_string(&saved).unwrap(), "# Contrato\n");
    let pieces = fs::read_dir(paths.backups_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("piece-"))
        .count();
    assert_eq!(pieces, 20);
    assert!(backup.exists(), "el respaldo nuevo se conserva");
}

/// Los nombres de pieza de la composición y de sus operaciones son kebab-case: un `../` no
/// puede resolver fuera del catálogo.
#[test]
fn composition_names_cannot_escape_the_catalog() {
    let (_dir, paths) = sandbox();
    let id = personal(&paths);
    let err = edit_composition(
        &paths,
        &id,
        &CompositionEdit::Connect {
            kind: PieceKind::Instructions,
            name: "../../Documents/notas".into(),
            to: None,
            exclusive: false,
            codex: None,
            corporate: false,
        },
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("no es un nombre de pieza válido"),
        "{err}"
    );
    let err = profile::save_text(
        &paths,
        &id,
        "schema = 2\n[meta]\nname = \"Personal\"\n[orchestrator]\ninstructions = [\"../fuera\"]\n",
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("no es un nombre de pieza válido"),
        "{err}"
    );
}
