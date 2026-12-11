//! Pruebas de «Piezas en las dos capas» (`docs/spec/19-perfiles-modulares.md`): qué
//! detecta `overlap::check` para cada tipo de pieza en las dos direcciones (política →
//! perfiles y perfil → política activa) y qué deja `overlap::remove_from_profile`.
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use reins_core::compose::PieceKind;
use reins_core::layer::Origin;
use reins_core::overlap::{self, Sameness};
use reins_core::{Paths, corporate, migrate, profile};

fn sandbox() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::for_home(dir.path());
    fs::create_dir_all(&paths.claude_dir).unwrap();
    fs::create_dir_all(&paths.codex_dir).unwrap();
    migrate::ensure(&paths).unwrap();
    (dir, paths)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Perfil «Alfa» (activo) con piezas de todos los tipos conectadas al orquestador y a sus
/// subagentes, una skill y un subagente que vienen del corporativo; «Beta» con la misma
/// skill; y «Gamma», un perfil del esquema 1 que se ignora.
fn personal_setup(paths: &Paths) -> (String, String, String) {
    let catalog = paths.catalog_dir();
    write(
        &catalog.join("skills/pdf/SKILL.md"),
        "---\nname: pdf\ndescription: PDFs.\n---\nCuerpo\n",
    );
    write(
        &catalog.join("agents/ui/agent.toml"),
        "description = \"Diseña pantallas.\"\ninstructions = \"Diseña.\"\n",
    );
    write(
        &catalog.join("agents/qa/agent.toml"),
        "description = \"Revisa calidad.\"\ninstructions = \"Revisa.\"\n",
    );
    write(
        &catalog.join("mcp/docs.toml"),
        "type = \"http\"\nurl = \"https://docs.example/mcp\"\n",
    );
    write(
        &catalog.join("mcp/local.toml"),
        "type = \"stdio\"\ncommand = \"npx\"\nargs = [\"srv\"]\n",
    );
    write(
        &catalog.join("hooks/fmt/hook.toml"),
        "event = \"PostToolUse\"\ncommand = \"echo fmt\"\n",
    );
    write(&catalog.join("instructions/reglas.md"), "# Reglas\n");

    let alfa = profile::create(paths, "Alfa", None).unwrap();
    profile::save_text(
        paths,
        &alfa,
        r#"schema = 2
[meta]
name = "Alfa"
[orchestrator]
instructions = ["reglas"]
skills = ["pdf", { name = "acme-skill", from = "corporate" }]
mcp = ["docs"]
hooks = ["fmt"]
delegates = ["ui", "qa"]
[agents.ui]
skills = ["pdf"]
mcp = ["docs", "local"]
hooks = ["fmt"]
delegates = ["qa"]
[agents.qa]
[agents.sec]
from = "corporate"
"#,
    )
    .unwrap();
    profile::activate(paths, Some(&alfa)).unwrap();

    let beta = profile::create(paths, "Beta", None).unwrap();
    profile::save_text(
        paths,
        &beta,
        "schema = 2\n[meta]\nname = \"Beta\"\n[orchestrator]\nskills = [\"pdf\"]\n",
    )
    .unwrap();

    // Un perfil del esquema 1 escrito a mano (save_text lo convertiría en composición).
    let gamma = profile::create(paths, "Gamma", None).unwrap();
    fs::write(
        profile::profile_file(paths, &gamma),
        "schema = 1\n[meta]\nname = \"Gamma\"\n",
    )
    .unwrap();
    (alfa, beta, gamma)
}

#[test]
fn policy_side_finds_each_kind_of_piece_in_personal_profiles() {
    let (_dir, paths) = sandbox();
    let (alfa, beta, _gamma) = personal_setup(&paths);
    corporate::create(&paths, "Acme").unwrap();
    let corp = profile::corporate_catalog(&paths);
    let policy = profile::POLICY_TARGET;

    // Skill idéntica (se copiará la personal) en dos perfiles: un solo hallazgo con los dos.
    let found = overlap::check(&paths, policy, PieceKind::Skill, "pdf", false).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    let pdf = &found[0];
    assert_eq!(pdf.other, Origin::Personal);
    assert_eq!(pdf.sameness, Sameness::Identical);
    assert!(!pdf.duplicated_in_clients);
    let ids: Vec<&str> = pdf.profiles.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec![alfa.as_str(), beta.as_str()], "Gamma se ignora");
    assert!(pdf.profiles[0].active && !pdf.profiles[1].active);
    assert_eq!(pdf.profiles[0].dependents, vec!["conectado a «ui»"]);
    assert!(pdf.profiles[1].dependents.is_empty());

    // La corporativa ya existe con otro contenido (carpetas distintas).
    write(
        &corp.skill_dir("pdf").join("SKILL.md"),
        "---\nname: pdf\ndescription: Otra.\n---\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Skill, "pdf", false).unwrap();
    assert_eq!(found[0].sameness, Sameness::Different);
    // Con el mismo contenido, idéntica (comparación archivo a archivo).
    fs::copy(
        paths.catalog_dir().join("skills/pdf/SKILL.md"),
        corp.skill_dir("pdf").join("SKILL.md"),
    )
    .unwrap();
    let found = overlap::check(&paths, policy, PieceKind::Skill, "pdf", true).unwrap();
    assert_eq!(found[0].sameness, Sameness::Identical);
    // Una carpeta frente a un archivo no se puede comparar: cuenta como distinta.
    fs::remove_dir_all(corp.skill_dir("pdf")).unwrap();
    write(&corp.skill_dir("pdf"), "no es una carpeta");
    let found = overlap::check(&paths, policy, PieceKind::Skill, "pdf", false).unwrap();
    assert_eq!(found[0].sameness, Sameness::Different);

    // MCP con el mismo nombre: se comparan los archivos.
    write(
        &corp.mcp_file("docs"),
        &fs::read_to_string(paths.catalog_dir().join("mcp/docs.toml")).unwrap(),
    );
    let found = overlap::check(&paths, policy, PieceKind::Mcp, "docs", true).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].sameness, Sameness::Identical);
    assert_eq!(found[0].profiles[0].dependents, vec!["conectado a «ui»"]);
    write(
        &corp.mcp_file("docs"),
        "type = \"http\"\nurl = \"https://otra.example/mcp\"\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Mcp, "docs", true).unwrap();
    assert_eq!(found[0].sameness, Sameness::Different);

    // MCP con otro nombre y el mismo destino (url o comando): dos copias en los clientes.
    write(
        &corp.mcp_file("documentos"),
        "type = \"http\"\nurl = \"https://docs.example/mcp\"\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Mcp, "documentos", true).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].name, "docs");
    assert_eq!(found[0].sameness, Sameness::Similar);
    assert!(found[0].duplicated_in_clients);
    write(
        &corp.mcp_file("servidor"),
        "type = \"stdio\"\ncommand = \"npx\"\nargs = [\"srv\"]\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Mcp, "servidor", true).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].name, "local");
    assert_eq!(found[0].sameness, Sameness::Similar);
    // Mismo comando con otros argumentos: no se parecen.
    write(
        &corp.mcp_file("otro"),
        "type = \"stdio\"\ncommand = \"npx\"\nargs = [\"otro\"]\n",
    );
    assert!(
        overlap::check(&paths, policy, PieceKind::Mcp, "otro", true)
            .unwrap()
            .is_empty()
    );

    // Un MCP que no está en ningún catálogo no se parece a nada.
    assert!(
        overlap::check(&paths, policy, PieceKind::Mcp, "inexistente", false)
            .unwrap()
            .is_empty()
    );

    // Hook con el mismo nombre; con otro nombre nunca se parece.
    let found = overlap::check(&paths, policy, PieceKind::Hook, "fmt", false).unwrap();
    assert_eq!(found[0].sameness, Sameness::Identical);
    assert_eq!(found[0].profiles[0].dependents, vec!["conectado a «ui»"]);
    write(
        &corp.hook_dir("fmt2").join("hook.toml"),
        "event = \"PostToolUse\"\ncommand = \"echo fmt\"\n",
    );
    assert!(
        overlap::check(&paths, policy, PieceKind::Hook, "fmt2", true)
            .unwrap()
            .is_empty()
    );

    // Subagentes: lo que depende de cada uno en el perfil.
    let found = overlap::check(&paths, policy, PieceKind::Agent, "ui", false).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].profiles[0].dependents,
        vec![
            "tiene conectado: pdf, docs, local, fmt".to_string(),
            "delega en otros subagentes".to_string()
        ]
    );
    let found = overlap::check(&paths, policy, PieceKind::Agent, "qa", false).unwrap();
    assert_eq!(found[0].profiles[0].dependents, vec!["«ui» delega en él"]);
    // El subagente que el perfil toma del corporativo no es un duplicado.
    assert!(
        overlap::check(&paths, policy, PieceKind::Agent, "sec", true)
            .unwrap()
            .is_empty()
    );
    // Un subagente que no está en ningún catálogo no se parece a nada.
    assert!(
        overlap::check(&paths, policy, PieceKind::Agent, "fantasma", false)
            .unwrap()
            .is_empty()
    );
    // Una skill del corporativo referenciada desde el perfil tampoco es un duplicado.
    assert!(
        overlap::check(&paths, policy, PieceKind::Skill, "acme-skill", true)
            .unwrap()
            .is_empty()
    );

    // Instrucciones con otro nombre y el mismo texto: parecidas, y siempre se duplican.
    write(&corp.instructions_file("normas"), "# Reglas\n\n");
    let found = overlap::check(&paths, policy, PieceKind::Instructions, "normas", true).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].name, "reglas");
    assert_eq!(found[0].sameness, Sameness::Similar);
    assert!(found[0].duplicated_in_clients);
    assert!(found[0].profiles[0].dependents.is_empty());
    // Un texto vacío o un bloque que no existe no se parecen a nada.
    write(&corp.instructions_file("vacio"), "  \n");
    assert!(
        overlap::check(&paths, policy, PieceKind::Instructions, "vacio", true)
            .unwrap()
            .is_empty()
    );
    assert!(
        overlap::check(&paths, policy, PieceKind::Instructions, "nada", true)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn profile_side_only_looks_at_the_active_policy() {
    let (_dir, paths) = sandbox();
    let (alfa, _beta, _gamma) = personal_setup(&paths);

    // Sin corporativo activo no hay nada que comparar.
    assert!(
        overlap::check(&paths, &alfa, PieceKind::Mcp, "docs", false)
            .unwrap()
            .is_empty()
    );

    let acme = corporate::create(&paths, "Acme").unwrap();
    let corp = profile::corporate_catalog(&paths);
    write(
        &corp.mcp_file("documentos"),
        "type = \"http\"\nurl = \"https://docs.example/mcp\"\n",
    );
    write(
        &corp.agent_dir("qa").join("agent.toml"),
        "description = \"Revisa calidad.\"\ninstructions = \"Revisa.\"\n",
    );
    profile::save_policy_text(
        &paths,
        "schema = 2\n[meta]\nname = \"Acme\"\n[orchestrator]\nmcp = [\"documentos\"]\n[agents.qa]\n",
    )
    .unwrap();

    // Una pieza del corporativo conectada al perfil es una referencia, no un duplicado.
    assert!(
        overlap::check(&paths, &alfa, PieceKind::Mcp, "documentos", true)
            .unwrap()
            .is_empty()
    );
    // MCP personal con el mismo destino que uno de la política: parecido y duplicado.
    let found = overlap::check(&paths, &alfa, PieceKind::Mcp, "docs", false).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].other, Origin::Corporate);
    assert_eq!(found[0].name, "documentos");
    assert_eq!(found[0].sameness, Sameness::Similar);
    assert!(found[0].duplicated_in_clients);
    assert!(found[0].profiles.is_empty());
    // Subagente con el mismo nombre y contenido: idéntico, llega una sola vez.
    let found = overlap::check(&paths, &alfa, PieceKind::Agent, "qa", false).unwrap();
    assert_eq!(found[0].sameness, Sameness::Identical);
    assert!(!found[0].duplicated_in_clients);

    // Una política del esquema 1 (escrita a mano) no se compara.
    fs::write(
        paths.corporate_dir_of(&acme).join("policy.toml"),
        "schema = 1\n[meta]\nname = \"Acme\"\n",
    )
    .unwrap();
    assert!(
        overlap::check(&paths, &alfa, PieceKind::Mcp, "docs", false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn removing_from_a_profile_keeps_the_catalog_and_other_connections() {
    let (_dir, paths) = sandbox();
    let (alfa, _beta, gamma) = personal_setup(&paths);

    let err = overlap::remove_from_profile(&paths, profile::POLICY_TARGET, PieceKind::Agent, "qa")
        .unwrap_err();
    assert!(err.to_string().contains("perfil personal"), "{err}");
    let err = overlap::remove_from_profile(&paths, &gamma, PieceKind::Skill, "pdf").unwrap_err();
    assert!(err.to_string().contains("formato de composición"), "{err}");

    let load = || {
        reins_core::compose::parse(
            &profile::load_text(&paths, &alfa).unwrap(),
            Path::new("alfa"),
        )
        .unwrap()
    };

    // Subagente: sale del perfil y de los delegados del orquestador; quien delega en él lo
    // conserva (el corporativo puede seguir aportándolo).
    overlap::remove_from_profile(&paths, &alfa, PieceKind::Agent, "qa").unwrap();
    let comp = load();
    assert!(!comp.agents.contains_key("qa"));
    assert_eq!(comp.orchestrator.delegates, Some(vec!["ui".to_string()]));
    assert_eq!(comp.agents["ui"].delegates, Some(vec!["qa".to_string()]));

    overlap::remove_from_profile(&paths, &alfa, PieceKind::Instructions, "reglas").unwrap();
    assert!(load().orchestrator.instructions.is_empty());

    // Skills, MCP y hooks salen del orquestador y de cada subagente.
    overlap::remove_from_profile(&paths, &alfa, PieceKind::Skill, "pdf").unwrap();
    let comp = load();
    let names = |list: &[reins_core::compose::PieceRef]| -> Vec<String> {
        list.iter().map(|p| p.name().to_string()).collect()
    };
    assert_eq!(names(&comp.orchestrator.skills), vec!["acme-skill"]);
    assert!(comp.agents["ui"].skills.is_empty());

    overlap::remove_from_profile(&paths, &alfa, PieceKind::Mcp, "docs").unwrap();
    let comp = load();
    assert!(comp.orchestrator.mcp.is_empty());
    assert_eq!(names(&comp.agents["ui"].mcp), vec!["local"]);

    overlap::remove_from_profile(&paths, &alfa, PieceKind::Hook, "fmt").unwrap();
    let comp = load();
    assert!(comp.orchestrator.hooks.is_empty());
    assert!(comp.agents["ui"].hooks.is_empty());

    // El catálogo no se toca.
    for piece in [
        "skills/pdf/SKILL.md",
        "agents/qa/agent.toml",
        "mcp/docs.toml",
        "hooks/fmt/hook.toml",
        "instructions/reglas.md",
    ] {
        assert!(paths.catalog_dir().join(piece).is_file(), "{piece}");
    }
}
