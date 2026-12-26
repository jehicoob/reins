//! Vista de pieza: leer, editar y guardar los archivos de una pieza del catálogo
//! (`docs/spec/20-vista-pieza.md`, «Contrato con el núcleo»).
//!
//! Una pieza (subagente, skill, MCP, hook o bloque de instrucciones) tiene una sola fuente:
//! sus archivos del catálogo. La interfaz edita el texto y pide al núcleo que sincronice los
//! campos de la cabecera en los dos sentidos ([`fields`], [`patch`] y [`set_body`]): nunca
//! serializa YAML ni TOML por su cuenta.
//!
//! - El YAML de una cabecera `---` se edita **por líneas**: solo cambian las líneas de la
//!   clave tocada, y se conservan el orden, los comentarios y las claves desconocidas.
//! - El TOML se edita con `toml_edit`, que conserva comentarios y formato.
//!
//! [`save`] valida cada archivo con las mismas reglas que al cargar la pieza, comprueba que
//! nadie lo cambió desde que se leyó, respalda lo que sobrescribe en
//! `backups/piece-<marca>/` y escribe todo o nada. Guardar nunca escribe en los clientes:
//! eso sigue siendo cosa de aplicar.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::compose::{self, AgentUse, Composition, PieceKind, PieceRef, Source};
use crate::error::{Error, Result};
use crate::fsutil::{sha256_hex, unique_dir, write_atomic};
use crate::history;
use crate::layer::{self, Provider};
use crate::library::{self, Scope};
use crate::merge::{self, Effective};
use crate::paths::Paths;
use crate::profile;

/// Tamaño máximo de un archivo extra de una skill que se devuelve con su texto. Los
/// mayores (y los binarios) no se listan: se ven con «Mostrar en Finder».
const MAX_EXTRA_BYTES: u64 = 1024 * 1024;

/// Longitud máxima de la descripción de una skill (la que admiten los clientes).
const MAX_SKILL_DESCRIPTION: usize = 1024;

/// Formato de un archivo de pieza: decide cómo se leen sus campos y su cuerpo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    /// Markdown con cabecera YAML (`claude.md`, `SKILL.md`).
    Frontmatter,
    /// Claves TOML (`agent.toml`, `codex.toml`, `mcp/<n>.toml`, `hook.toml`).
    Toml,
    /// Markdown sin cabecera (bloque de instrucciones).
    Markdown,
    /// Script de un hook.
    Script,
    /// Otro archivo de una skill (solo lectura).
    Text,
}

/// Un archivo de la pieza tal como lo ve la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PieceFile {
    /// `claude`, `codex`, `agent`, `skill`, `mcp`, `hook`, `script`, `instructions` o la
    /// ruta relativa de un archivo extra de una skill.
    pub id: String,
    /// Nombre para mostrar («claude.md · Claude Code», «SKILL.md», «check.sh»…).
    pub label: String,
    /// Ruta absoluta.
    pub path: PathBuf,
    /// Formato.
    pub format: FileFormat,
    /// En TOML, la clave cuyo valor es el cuerpo (`developer_instructions` en `codex.toml`,
    /// `instructions` en `agent.toml`).
    pub body_key: Option<String>,
    /// Contenido completo.
    pub text: String,
    /// SHA-256 de `text`, para detectar cambios hechos mientras se editaba.
    pub hash: String,
    /// Si se puede guardar desde la vista.
    pub editable: bool,
    /// `true` si el cliente recibe este archivo tal cual (sin inyecciones de la composición).
    pub literal: bool,
    /// Un cliente ya usa este archivo directamente desde el catálogo (skill enlazada, script
    /// de un hook, bloque de instrucciones enlazado o importado): guardarlo surte efecto al
    /// momento.
    pub live: bool,
}

/// Si «Sustituirlo solo aquí» (modelo del perfil) aplica en cada cliente (D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct ModelOverride {
    /// Claude Code.
    pub claude: bool,
    /// Codex.
    pub codex: bool,
}

/// Dónde está conectada una skill, un MCP, un hook o un bloque de instrucciones en la
/// composición del destino.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionUse {
    /// Conectada al orquestador (para todos).
    pub orchestrator: bool,
    /// Subagentes a los que está conectada.
    pub agents: Vec<String>,
    /// Clientes de destino de la referencia; vacío, todos.
    pub providers: Vec<Provider>,
    /// Catálogo de la referencia (`corporate` desde un perfil personal).
    pub from: Option<Source>,
    /// Posición entre las instrucciones del orquestador (solo bloques de instrucciones).
    pub position: Option<usize>,
}

/// Uso de la pieza en la composición del destino.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PieceUsage {
    /// Entrada del subagente en la composición.
    Agent(AgentUse),
    /// Conexiones de las demás piezas.
    Connection(ConnectionUse),
}

/// Una pieza con sus archivos, su uso en el destino y quién más la usa.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PieceDoc {
    /// Tipo.
    pub kind: PieceKind,
    /// Nombre.
    pub name: String,
    /// Catálogo del que sale.
    pub source: Source,
    /// Si se puede guardar desde este destino.
    pub editable: bool,
    /// Por qué no se puede editar, si es de solo lectura.
    pub readonly_reason: Option<String>,
    /// Archivos, el principal primero.
    pub files: Vec<PieceFile>,
    /// Entrada en la composición del destino; `None` si no la usa.
    pub usage: Option<PieceUsage>,
    /// Nombres de **otros** perfiles personales que usan la pieza.
    pub used_by: Vec<String>,
    /// Si la sustitución de modelo del perfil aplica en cada cliente.
    pub model_override: ModelOverride,
    /// Pieza corporativa vista desde un perfil personal cuyo catálogo personal tiene otra con
    /// el mismo nombre: esa versión personal no se usa mientras el corporativo esté activo.
    pub personal_version: bool,
}

/// Valor de un campo de la cabecera.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    /// `true` o `false`.
    Bool(bool),
    /// Número.
    Number(serde_json::Number),
    /// Texto.
    Text(String),
    /// Lista de textos.
    List(Vec<String>),
}

/// Cabecera que no se puede leer: dónde y por qué.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// Línea (desde 1) del archivo completo.
    pub line: usize,
    /// Motivo.
    pub message: String,
}

/// Campos de la cabecera y cuerpo de un archivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldsReport {
    /// Claves de primer nivel que la vista sabe representar (texto, número, booleano o
    /// lista de textos), en el orden del archivo. Las estructuras anidadas no aparecen: se
    /// editan en el texto.
    pub values: serde_json::Map<String, serde_json::Value>,
    /// El cuerpo según el formato.
    pub body: String,
    /// Cabecera ilegible: los campos quedan en solo lectura.
    pub error: Option<FieldError>,
}

/// Texto nuevo de un archivo de la pieza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceWrite {
    /// Id del archivo en [`PieceDoc::files`].
    pub id: String,
    /// Contenido completo.
    pub text: String,
    /// Huella del texto que se leyó ([`PieceFile::hash`]).
    pub expected_hash: String,
}

/// Resultado de guardar una pieza.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct PieceSaveOutcome {
    /// Si se escribió.
    pub saved: bool,
    /// Ids cuyo archivo cambió desde que se leyó (entonces no se escribió nada).
    pub changed: Vec<String>,
    /// Carpeta del respaldo, si se sobrescribió algo.
    pub backup: Option<PathBuf>,
    /// Si se archivó una versión de la política.
    pub policy_archived: bool,
    /// Algún archivo guardado ya lo usaban los clientes: el cambio está activo sin aplicar.
    pub live: bool,
    /// Pasos posteriores que fallaron tras guardar (índice de la biblioteca, versión de la
    /// política). Lo guardado se queda.
    pub warnings: Vec<String>,
}

// ------------------------------------------------------------------ lectura

/// Pieza localizada en el catálogo que le corresponde en un destino.
struct Located {
    /// Catálogo de la pieza.
    catalog: Catalog,
    /// Origen relativo al destino.
    source: Source,
    /// `true` si el destino es la política.
    policy: bool,
    /// Motivo de solo lectura, si lo es.
    readonly_reason: Option<String>,
    /// Composición del destino, si está en el esquema 2.
    comp: Option<Composition>,
}

/// Lee una pieza para la vista de pieza.
///
/// # Errors
/// Se niega si el nombre o el destino no son válidos, el perfil no existe o la pieza no está
/// en el catálogo que le corresponde.
pub fn read(paths: &Paths, target: &str, kind: PieceKind, name: &str) -> Result<PieceDoc> {
    let located = locate(paths, target, kind, name)?;
    let mut files = piece_files(paths, &located, kind, name)?;
    let mut model_override = ModelOverride::default();
    if kind == PieceKind::Agent {
        model_override.claude = !located
            .catalog
            .native_file(name, Provider::Claude)
            .is_file();
        model_override.codex = !located.catalog.native_file(name, Provider::Codex).is_file();
        mark_literal_natives(paths, target, name, &mut files);
    }
    let usage = located.comp.as_ref().and_then(|comp| {
        usage_in(
            comp,
            kind,
            name,
            located.source == Source::Corporate && !located.policy,
        )
    });
    let personal_version = located.source == Source::Corporate
        && !located.policy
        && piece_path(&profile::personal_catalog(paths), kind, name).exists();
    Ok(PieceDoc {
        personal_version,
        kind,
        name: name.to_string(),
        source: located.source,
        editable: located.readonly_reason.is_none(),
        readonly_reason: located.readonly_reason,
        files,
        usage,
        used_by: used_by(paths, target, kind, name, located.source)?,
        model_override,
    })
}

/// Busca el catálogo de la pieza en `target`: la política usa el del corporativo; un perfil,
/// el personal, salvo que la referencie con `from = "corporate"` (o solo exista allí).
fn locate(paths: &Paths, target: &str, kind: PieceKind, name: &str) -> Result<Located> {
    if !layer::is_kebab_case(name) {
        return Err(Error::Refused(tr!(
            "«{name}» no es un nombre de pieza válido",
            "“{name}” is not a valid piece name"
        )));
    }
    let personal = profile::personal_catalog(paths);
    let corporate = profile::corporate_catalog(paths);
    let located = if target == profile::POLICY_TARGET {
        let comp = profile::load_policy_text(paths)?.and_then(|t| composition(&t));
        Located {
            catalog: corporate,
            source: Source::Corporate,
            policy: true,
            readonly_reason: None,
            comp,
        }
    } else {
        if target.is_empty() || target.contains(['/', '\\']) || target.starts_with('.') {
            return Err(Error::Refused(tr!(
                "«{target}» no es un perfil válido",
                "“{target}” is not a valid profile"
            )));
        }
        let comp = composition(&profile::load_text(paths, target)?);
        let refs = |corporate_ref: bool| {
            comp.as_ref()
                .is_some_and(|c| usage_in(c, kind, name, corporate_ref).is_some())
        };
        let use_corporate = if refs(false) {
            false
        } else {
            refs(true)
                || (!piece_path(&personal, kind, name).exists()
                    && piece_path(&corporate, kind, name).exists())
        };
        if use_corporate {
            Located {
                catalog: corporate,
                source: Source::Corporate,
                policy: false,
                readonly_reason: Some(tr!(
                    "Lo decide la política «{}». Tu perfil no puede cambiarlo.",
                    "Decided by the policy “{}”. Your profile cannot change it.",
                    policy_name(paths)
                )),
                comp,
            }
        } else {
            Located {
                catalog: personal,
                source: Source::Own,
                policy: false,
                readonly_reason: None,
                comp,
            }
        }
    };
    if !piece_path(&located.catalog, kind, name).exists() {
        return Err(Error::Refused(tr!(
            "no existe la pieza «{name}» en el catálogo {}",
            "the piece “{name}” does not exist in the {} catalog",
            match located.source {
                Source::Own => "personal",
                Source::Corporate => pick("corporativo", "corporate"),
            }
        )));
    }
    Ok(located)
}

/// Nombre visible de la política activa (o el identificador del corporativo).
fn policy_name(paths: &Paths) -> String {
    profile::load_policy_text(paths)
        .ok()
        .flatten()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .and_then(|t| {
            t.get("meta")
                .and_then(|m| m.get("name"))
                .and_then(|n| n.as_str().map(str::to_string))
        })
        .filter(|n| !n.trim().is_empty())
        .or_else(|| paths.active_corporate())
        .unwrap_or_else(|| pick("corporativa", "corporate").to_string())
}

/// Carpeta o archivo de la pieza en un catálogo.
fn piece_path(catalog: &Catalog, kind: PieceKind, name: &str) -> PathBuf {
    match kind {
        PieceKind::Skill => catalog.skill_dir(name),
        PieceKind::Agent => catalog.agent_dir(name),
        PieceKind::Mcp => catalog.mcp_file(name),
        PieceKind::Hook => catalog.hook_dir(name),
        PieceKind::Instructions => catalog.instructions_file(name),
    }
}

/// Composición del texto, o `None` si es del esquema 1 o no es válida.
fn composition(text: &str) -> Option<Composition> {
    compose::is_composition(text)
        .then(|| compose::parse(text, Path::new("<perfil>")).ok())
        .flatten()
}

/// Datos fijos de un archivo antes de leerlo.
struct Spec<'a> {
    id: &'a str,
    label: String,
    path: PathBuf,
    format: FileFormat,
    body_key: Option<&'a str>,
}

/// Lee un archivo de la pieza.
fn read_file(spec: Spec, editable: bool, literal: bool) -> Result<PieceFile> {
    let text = std::fs::read_to_string(&spec.path).map_err(|e| Error::io(&spec.path, e))?;
    Ok(PieceFile {
        id: spec.id.to_string(),
        label: spec.label,
        path: spec.path,
        format: spec.format,
        body_key: spec.body_key.map(str::to_string),
        hash: sha256_hex(text.as_bytes()),
        text,
        editable,
        literal,
        live: false,
    })
}

/// Archivos de la pieza, el principal primero. Los nativos de un subagente salen con
/// `literal = false`: [`mark_literal_natives`] lo calcula aparte.
fn piece_files(
    paths: &Paths,
    located: &Located,
    kind: PieceKind,
    name: &str,
) -> Result<Vec<PieceFile>> {
    let editable = located.readonly_reason.is_none();
    let catalog = &located.catalog;
    let mut files = Vec::new();
    let mut push = |spec: Spec, editable: bool, literal: bool| -> Result<()> {
        if spec.path.is_file() {
            files.push(read_file(spec, editable, literal)?);
        }
        Ok(())
    };
    match kind {
        PieceKind::Agent => {
            push(
                Spec {
                    id: "claude",
                    label: "claude.md · Claude Code".into(),
                    path: catalog.native_file(name, Provider::Claude),
                    format: FileFormat::Frontmatter,
                    body_key: None,
                },
                editable,
                false,
            )?;
            push(
                Spec {
                    id: "codex",
                    label: "codex.toml · Codex".into(),
                    path: catalog.native_file(name, Provider::Codex),
                    format: FileFormat::Toml,
                    body_key: Some("developer_instructions"),
                },
                editable,
                false,
            )?;
            push(
                Spec {
                    id: "agent",
                    label: "agent.toml".into(),
                    path: catalog.agent_dir(name).join("agent.toml"),
                    format: FileFormat::Toml,
                    body_key: Some("instructions"),
                },
                editable,
                false,
            )?;
        }
        PieceKind::Skill => {
            let dir = catalog.skill_dir(name);
            // Las skills se enlazan en los clientes: reciben sus archivos tal cual.
            push(
                Spec {
                    id: "skill",
                    label: "SKILL.md".into(),
                    path: dir.join("SKILL.md"),
                    format: FileFormat::Frontmatter,
                    body_key: None,
                },
                editable,
                true,
            )?;
            for relative in crate::fsutil::list_files(&dir)? {
                let id = relative.to_string_lossy().replace('\\', "/");
                let path = dir.join(&relative);
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_EXTRA_BYTES);
                if id == "SKILL.md" || !small {
                    continue;
                }
                // Los binarios no son texto: no se listan.
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                files.push(PieceFile {
                    label: id.clone(),
                    id,
                    path,
                    format: FileFormat::Text,
                    body_key: None,
                    hash: sha256_hex(text.as_bytes()),
                    text,
                    editable: false,
                    literal: true,
                    live: false,
                });
            }
        }
        PieceKind::Mcp => push(
            Spec {
                id: "mcp",
                label: format!("{name}.toml"),
                path: catalog.mcp_file(name),
                format: FileFormat::Toml,
                body_key: None,
            },
            editable,
            false,
        )?,
        PieceKind::Hook => {
            let dir = catalog.hook_dir(name);
            push(
                Spec {
                    id: "hook",
                    label: "hook.toml".into(),
                    path: dir.join("hook.toml"),
                    format: FileFormat::Toml,
                    body_key: None,
                },
                editable,
                false,
            )?;
            if let Some(script) = hook_script(&dir, &paths.home) {
                let label = script
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                push(
                    Spec {
                        id: "script",
                        label,
                        path: script,
                        format: FileFormat::Script,
                        body_key: None,
                    },
                    editable,
                    false,
                )?;
            }
        }
        PieceKind::Instructions => push(
            Spec {
                id: "instructions",
                label: format!("{name}.md"),
                path: catalog.instructions_file(name),
                format: FileFormat::Markdown,
                body_key: None,
            },
            editable,
            false,
        )?,
    }
    for file in &mut files {
        file.live = live_in_clients(paths, kind, name, catalog, &file.path);
    }
    Ok(files)
}

/// `true` si un cliente ya usa `file` directamente desde el catálogo, de modo que guardarlo
/// surte efecto sin aplicar: la carpeta de una skill enlazada en `~/.claude/skills` o
/// `~/.agents/skills`, un bloque de instrucciones al que apunta un enlace o una `@importación`,
/// o el script de un hook que nombran los hooks instalados.
fn live_in_clients(
    paths: &Paths,
    kind: PieceKind,
    name: &str,
    catalog: &Catalog,
    file: &Path,
) -> bool {
    // `canonicalize` resuelve igual enlaces simbólicos y junctions de Windows.
    let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    match kind {
        PieceKind::Skill => {
            let dir = catalog.skill_dir(name);
            [
                paths.claude_dir.join("skills").join(name),
                paths.agents_skills_dir.join(name),
            ]
            .iter()
            .any(|link| crate::fsutil::is_symlink(link) && same(link, &dir))
        }
        PieceKind::Instructions => {
            let entries = [
                paths.claude_dir.join("CLAUDE.md"),
                paths.codex_dir.join("AGENTS.md"),
            ];
            entries.iter().any(|entry| {
                if crate::fsutil::is_symlink(entry) {
                    return same(entry, file);
                }
                let import = crate::render::import_line(file);
                std::fs::read_to_string(entry)
                    .is_ok_and(|text| text.lines().any(|l| l.trim() == import))
            })
        }
        PieceKind::Hook => {
            // Solo el script se ejecuta desde el catálogo; `hook.toml` se traduce al aplicar.
            if file.file_name().is_some_and(|n| n == "hook.toml") {
                return false;
            }
            // En el JSON la ruta aparece escapada (en Windows, `C:\\Users\\…`).
            let path = file.display().to_string();
            let escaped = serde_json::to_string(&path).unwrap_or_default();
            let escaped = escaped.trim_matches('"');
            [
                paths.claude_dir.join("settings.json"),
                paths.codex_dir.join("hooks.json"),
            ]
            .iter()
            .any(|f| {
                std::fs::read_to_string(f)
                    .is_ok_and(|text| text.contains(&path) || text.contains(escaped))
            })
        }
        PieceKind::Agent | PieceKind::Mcp => false,
    }
}

/// Script de un hook: el que nombra su comando con [`crate::catalog::DIR_MARK`], si existe
/// dentro de su carpeta. Un `hook.toml` ilegible no tiene script (la vista enseña igual su texto).
fn hook_script(dir: &Path, home: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir.join("hook.toml")).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    let command = crate::catalog::expand_dir_mark(table.get("command")?.as_str()?, dir);
    // Contención real (resolviendo `..` y enlaces): un comando como `{dir}/../../.zshrc` no
    // convierte en «script» de la pieza un archivo de fuera del catálogo.
    crate::browse::script_in_command(&command, home)
        .filter(|s| crate::fsutil::contained(s, dir).is_some())
}

/// Configuración efectiva de `target`: la política sola, o la política y el perfil.
fn effective_for(paths: &Paths, target: &str) -> Option<Effective> {
    let corporate = profile::load_policy(paths).ok().flatten();
    if target == profile::POLICY_TARGET {
        return Some(merge::merge(corporate.as_ref(), None));
    }
    let personal = profile::load(paths, target).ok()?;
    Some(merge::merge(corporate.as_ref(), Some(&personal)))
}

/// Marca `literal` en los archivos nativos de un subagente que el cliente recibe tal cual
/// en la configuración efectiva de `target`. Si no se puede calcular, quedan en `false`.
fn mark_literal_natives(paths: &Paths, target: &str, name: &str, files: &mut [PieceFile]) {
    let Some(effective) = effective_for(paths, target) else {
        return;
    };
    let Some(agent) = effective.agents.iter().find(|a| a.value.name == name) else {
        return;
    };
    for file in files.iter_mut() {
        let provider = match file.id.as_str() {
            "claude" => Provider::Claude,
            "codex" => Provider::Codex,
            _ => continue,
        };
        file.literal = crate::render::native_installed_as_is(
            &file.path,
            &file.text,
            &agent.value,
            provider,
            &effective,
        );
    }
}

/// `true` si una referencia sale del catálogo pedido: `corporate_ref` busca las que vienen
/// del corporativo (desde un perfil personal); si no, las propias.
fn same_source(from: Option<Source>, corporate_ref: bool) -> bool {
    (from == Some(Source::Corporate)) == corporate_ref
}

/// Uso de la pieza en una composición, o `None` si no la usa desde ese catálogo.
fn usage_in(
    comp: &Composition,
    kind: PieceKind,
    name: &str,
    corporate_ref: bool,
) -> Option<PieceUsage> {
    match kind {
        PieceKind::Agent => comp
            .agents
            .get(name)
            .filter(|u| same_source(u.from, corporate_ref))
            .map(|u| PieceUsage::Agent(u.clone())),
        PieceKind::Instructions => (!corporate_ref)
            .then(|| {
                comp.orchestrator
                    .instructions
                    .iter()
                    .position(|n| n == name)
            })
            .flatten()
            .map(|position| {
                PieceUsage::Connection(ConnectionUse {
                    orchestrator: true,
                    agents: Vec::new(),
                    providers: Vec::new(),
                    from: None,
                    position: Some(position),
                })
            }),
        kind => {
            let pick = |skills: &[PieceRef], mcp: &[PieceRef], hooks: &[PieceRef]| {
                match kind {
                    PieceKind::Skill => skills,
                    PieceKind::Mcp => mcp,
                    _ => hooks,
                }
                .iter()
                .find(|p| p.name() == name && same_source(p.from(), corporate_ref))
                .cloned()
            };
            let o = &comp.orchestrator;
            let global = pick(&o.skills, &o.mcp, &o.hooks);
            let mut first = global.clone();
            let mut agents = Vec::new();
            for (agent, usage) in &comp.agents {
                if let Some(piece) = pick(&usage.skills, &usage.mcp, &usage.hooks) {
                    agents.push(agent.clone());
                    first.get_or_insert(piece);
                }
            }
            first.map(|piece| {
                PieceUsage::Connection(ConnectionUse {
                    orchestrator: global.is_some(),
                    agents,
                    providers: piece.providers().to_vec(),
                    from: piece.from(),
                    position: None,
                })
            })
        }
    }
}

/// Nombres de los otros perfiles personales que usan la pieza del mismo catálogo.
fn used_by(
    paths: &Paths,
    target: &str,
    kind: PieceKind,
    name: &str,
    source: Source,
) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for summary in profile::list(paths)? {
        if summary.id == target {
            continue;
        }
        let Some(comp) = profile::load_text(paths, &summary.id)
            .ok()
            .and_then(|t| composition(&t))
        else {
            continue;
        };
        if usage_in(&comp, kind, name, source == Source::Corporate).is_some() {
            out.push(summary.name);
        }
    }
    Ok(out)
}

/// Se niega a fijar el modelo de `name` en `provider` si el subagente tiene archivo nativo
/// para ese cliente: el núcleo lo instala tal cual y no aplicaría la sustitución (D2).
///
/// # Errors
/// [`Error::Refused`] con el motivo.
pub(crate) fn refuse_native_model(
    paths: &Paths,
    policy: bool,
    comp: &Composition,
    name: &str,
    provider: Provider,
) -> Result<()> {
    let corporate = policy || comp.agents.get(name).and_then(|u| u.from) == Some(Source::Corporate);
    let catalog = if corporate {
        profile::corporate_catalog(paths)
    } else {
        profile::personal_catalog(paths)
    };
    if catalog.native_file(name, provider).is_file() {
        let client = match provider {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
        };
        return Err(Error::Refused(tr!(
            "«{name}» tiene archivo nativo para {client}: se instala tal cual y no aplica el \
             modelo del perfil; cámbialo en su archivo",
            "“{name}” has a native file for {client}: it is installed as is and does not \
             use the profile's model; change it in its file"
        )));
    }
    Ok(())
}

// ------------------------------------------------------------------ campos

/// Campos de la cabecera y cuerpo de `text` según su formato.
///
/// Nunca falla: si la cabecera no se puede leer, `values` queda vacío y `error` dice en qué
/// línea y por qué.
pub fn fields(format: FileFormat, body_key: Option<&str>, text: &str) -> FieldsReport {
    match format {
        FileFormat::Frontmatter => yaml_fields(text),
        FileFormat::Toml => toml_fields(body_key, text),
        FileFormat::Markdown | FileFormat::Script | FileFormat::Text => FieldsReport {
            values: serde_json::Map::new(),
            body: text.to_string(),
            error: None,
        },
    }
}

/// Texto con la clave `key` de primer nivel cambiada a `value` (`None` la quita). El resto
/// del archivo queda igual.
///
/// `body_key` no cambia el resultado: se recibe para que el contrato con la interfaz sea el
/// mismo que el de [`fields`] y [`set_body`].
///
/// # Errors
/// Se niega si la cabecera es ilegible, el formato no tiene cabecera, la clave no se puede
/// escribir o es una tabla TOML.
pub fn patch(
    format: FileFormat,
    body_key: Option<&str>,
    text: &str,
    key: &str,
    value: Option<&FieldValue>,
) -> Result<String> {
    let _ = body_key; // Ver la documentación: no interviene en el cambio.
    match format {
        FileFormat::Frontmatter => patch_yaml(text, key, value),
        FileFormat::Toml => patch_toml(text, key, value),
        other => Err(no_header(other)),
    }
}

/// Texto con el cuerpo sustituido y la cabecera intacta. En los formatos sin cabecera, el
/// cuerpo es el texto entero.
///
/// # Errors
/// Se niega si la cabecera es ilegible o el archivo TOML no tiene clave de cuerpo.
pub fn set_body(
    format: FileFormat,
    body_key: Option<&str>,
    text: &str,
    body: &str,
) -> Result<String> {
    match format {
        FileFormat::Frontmatter => set_yaml_body(text, body),
        FileFormat::Toml => {
            let key = body_key.ok_or_else(|| {
                Error::Refused(
                    pick(
                        "este archivo TOML no tiene cuerpo: edita sus campos",
                        "this TOML file has no body: edit its fields",
                    )
                    .into(),
                )
            })?;
            patch_toml(text, key, Some(&FieldValue::Text(body.to_string())))
        }
        FileFormat::Markdown | FileFormat::Script | FileFormat::Text => Ok(body.to_string()),
    }
}

/// Error de un formato sin cabecera.
fn no_header(format: FileFormat) -> Error {
    let name = match format {
        FileFormat::Markdown => "markdown",
        FileFormat::Script => "script",
        _ => "text",
    };
    Error::Refused(tr!(
        "el formato «{name}» no tiene cabecera: edita el texto",
        "the format “{name}” has no header: edit the text"
    ))
}

/// Error de una cabecera ilegible.
fn unreadable(error: FieldError) -> Error {
    Error::Refused(tr!(
        "la cabecera no se puede leer (línea {}): {}",
        "the header cannot be read (line {}): {}",
        error.line,
        error.message
    ))
}

// ------------------------------------------------------------------ YAML por líneas

/// Una clave de primer nivel de la cabecera y las líneas que ocupa.
#[derive(Debug, Clone)]
struct KeySpan {
    /// Clave.
    key: String,
    /// Primera línea (índice en [`Header::lines`]).
    start: usize,
    /// Línea siguiente a la última que le pertenece (sin las vacías del final).
    end: usize,
}

/// Cabecera YAML localizada en el texto.
#[derive(Debug)]
struct Header<'a> {
    /// Todas las líneas del texto, con su salto de línea.
    lines: Vec<&'a str>,
    /// Índice de la línea `---` que cierra la cabecera.
    close: usize,
    /// Claves de primer nivel en orden.
    keys: Vec<KeySpan>,
}

impl Header<'_> {
    /// Texto que sigue a la cabecera.
    fn rest(&self) -> String {
        self.lines[self.close + 1..].concat()
    }

    /// Clave por nombre.
    fn find(&self, key: &str) -> Option<&KeySpan> {
        self.keys.iter().find(|k| k.key == key)
    }
}

/// Línea sin el salto final.
fn bare(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

/// Contenido de un elemento `- x` de una lista, si la línea lo es.
fn list_item(trimmed: &str) -> bool {
    trimmed == "-" || trimmed.starts_with("- ")
}

/// Separa `clave: valor` en una línea de primer nivel.
fn split_key(line: &str) -> Option<(&str, &str)> {
    let colon = line
        .char_indices()
        .find(|&(i, c)| c == ':' && line[i + 1..].chars().next().is_none_or(char::is_whitespace))
        .map(|(i, _)| i)?;
    let key = line[..colon].trim();
    let invalid = key.is_empty()
        || key.starts_with([
            '"', '\'', '[', '{', '?', '&', '*', '!', '|', '>', '%', '@', '`',
        ]);
    (!invalid).then(|| (key, line[colon + 1..].trim()))
}

/// `true` si un valor que empieza por comillas o corchetes se cierra.
fn closed(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some('"') => {
            let mut escaped = false;
            for c in chars {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => return true,
                    _ => {}
                }
            }
            false
        }
        Some('\'') => {
            // `''` es una comilla dentro del texto.
            let rest: Vec<char> = chars.collect();
            let mut i = 0;
            while i < rest.len() {
                if rest[i] == '\'' {
                    if rest.get(i + 1) == Some(&'\'') {
                        i += 2;
                        continue;
                    }
                    return true;
                }
                i += 1;
            }
            false
        }
        Some('[') => value.contains(']'),
        Some('{') => value.contains('}'),
        _ => true,
    }
}

/// Localiza la cabecera y sus claves de primer nivel.
///
/// Es una lectura por líneas, no un analizador YAML: reconoce `clave: valor`, las
/// continuaciones sangradas, las listas (también al nivel de la clave), los comentarios y
/// las líneas vacías, y rechaza lo que no sabe delimitar con su línea.
fn scan_header(text: &str) -> std::result::Result<Header<'_>, FieldError> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.first().map(|l| bare(l).trim_end()) != Some("---") {
        return Err(FieldError {
            line: 1,
            message: pick(
                "falta la cabecera: el archivo debe empezar por `---`",
                "the header is missing: the file must start with `---`",
            )
            .into(),
        });
    }
    let close = (1..lines.len())
        .find(|&i| bare(lines[i]).trim_end() == "---")
        .ok_or_else(|| FieldError {
            line: 1,
            message: pick(
                "la cabecera no se cierra con `---`",
                "the header is not closed with `---`",
            )
            .into(),
        })?;
    let mut keys: Vec<KeySpan> = Vec::new();
    // Clave abierta, si su valor está vacío (admite una lista al mismo nivel) y su valor
    // unido, para comprobar comillas y corchetes al cerrarla.
    let mut open: Option<(KeySpan, bool, String)> = None;
    let finish = |open: Option<(KeySpan, bool, String)>,
                  keys: &mut Vec<KeySpan>|
     -> std::result::Result<(), FieldError> {
        if let Some((span, _, value)) = open {
            if !closed(&value) {
                return Err(FieldError {
                    line: span.start + 1,
                    message: tr!(
                        "el valor de «{}» no cierra sus comillas o corchetes",
                        "the value of “{}” does not close its quotes or brackets",
                        span.key
                    ),
                });
            }
            keys.push(span);
        }
        Ok(())
    };
    for (i, raw) in lines.iter().enumerate().take(close).skip(1) {
        let line = bare(raw);
        let trimmed = line.trim();
        let top_level = !line.starts_with([' ', '\t']);
        if trimmed.is_empty() {
            continue;
        }
        if top_level && trimmed.starts_with('#') {
            finish(open.take(), &mut keys)?;
            continue;
        }
        if top_level && list_item(trimmed) {
            match open.as_mut() {
                Some((span, true, _)) => span.end = i + 1,
                _ => {
                    return Err(FieldError {
                        line: i + 1,
                        message: pick("elemento de lista sin clave", "list item without a key")
                            .into(),
                    });
                }
            }
            continue;
        }
        if top_level {
            finish(open.take(), &mut keys)?;
            let (key, value) = split_key(line).ok_or_else(|| FieldError {
                line: i + 1,
                message: pick("se esperaba `clave: valor`", "expected `key: value`").into(),
            })?;
            if keys.iter().any(|k| k.key == key) {
                return Err(FieldError {
                    line: i + 1,
                    message: tr!(
                        "la clave «{key}» está repetida",
                        "the key “{key}” is repeated"
                    ),
                });
            }
            let empty = value.is_empty() || value.starts_with('#');
            open = Some((
                KeySpan {
                    key: key.to_string(),
                    start: i,
                    end: i + 1,
                },
                empty,
                value.to_string(),
            ));
            continue;
        }
        match open.as_mut() {
            Some((span, _, value)) => {
                span.end = i + 1;
                value.push(' ');
                value.push_str(trimmed);
            }
            None => {
                return Err(FieldError {
                    line: i + 1,
                    message: pick(
                        "línea sangrada fuera de una clave",
                        "indented line outside a key",
                    )
                    .into(),
                });
            }
        }
    }
    finish(open, &mut keys)?;
    Ok(Header { lines, close, keys })
}

/// Valor JSON de un valor del lector de frontmatter (`None` si es una estructura anidada).
fn yaml_value(value: crate::frontmatter::Value) -> Option<serde_json::Value> {
    use crate::frontmatter::Value;
    Some(match value {
        Value::Text(text) => serde_json::Value::String(text),
        Value::Bool(flag) => serde_json::Value::Bool(flag),
        Value::Int(number) => serde_json::Value::from(number),
        Value::List(items) => serde_json::Value::from(items),
        Value::Nested => return None,
    })
}

/// Campos y cuerpo de un Markdown con cabecera YAML.
fn yaml_fields(text: &str) -> FieldsReport {
    match scan_header(text) {
        Err(error) => {
            // Sin cabecera cerrada, todo el texto es cuerpo; con ella, lo que la sigue.
            let body = text
                .split_inclusive('\n')
                .enumerate()
                .skip(1)
                .find(|(_, l)| bare(l).trim_end() == "---")
                .map(|(i, _)| text.split_inclusive('\n').skip(i + 1).collect::<String>())
                .unwrap_or_else(|| text.to_string());
            FieldsReport {
                values: serde_json::Map::new(),
                body: body.trim_start_matches(['\n', '\r']).to_string(),
                error: Some(error),
            }
        }
        Ok(header) => {
            let entries = crate::frontmatter::parse(text)
                .map(|f| f.entries)
                .unwrap_or_default();
            let values = entries
                .into_iter()
                .filter_map(|(k, v)| yaml_value(v).map(|v| (k, v)))
                .collect();
            FieldsReport {
                values,
                body: header.rest().trim_start_matches(['\n', '\r']).to_string(),
                error: None,
            }
        }
    }
}

/// `true` si la clave se puede escribir sin comillas.
fn plain_key(key: &str) -> bool {
    !key.is_empty()
        && !key.starts_with('-')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `true` si el texto puede ir como escalar YAML sin comillas y se lee igual (como texto).
fn plain_safe(text: &str) -> bool {
    const RESERVED: [&str; 11] = [
        "true", "false", "yes", "no", "on", "off", "null", "~", "y", "n", "",
    ];
    let lower = text.to_ascii_lowercase();
    text == text.trim()
        && !RESERVED.contains(&lower.as_str())
        && !text.chars().any(char::is_control)
        && !text.starts_with([
            '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%',
            '@', '`',
        ])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.ends_with(':')
        && text.parse::<f64>().is_err()
}

/// Escalar YAML: sin comillas si es seguro; si no, entre comillas dobles con escapes JSON
/// (que también son YAML válido).
fn yaml_scalar(text: &str) -> String {
    if plain_safe(text) {
        text.to_string()
    } else {
        serde_json::Value::String(text.to_string()).to_string()
    }
}

/// Líneas de una clave con su valor. `flow` conserva una lista en línea (`[a, b]`) e
/// `indent` la sangría de los elementos de una lista en bloque.
fn yaml_lines(key: &str, value: &FieldValue, flow: bool, indent: &str) -> String {
    match value {
        FieldValue::Bool(flag) => format!("{key}: {flag}\n"),
        FieldValue::Number(number) => format!("{key}: {number}\n"),
        FieldValue::Text(text) => format!("{key}: {}\n", yaml_scalar(text)),
        FieldValue::List(items) if items.is_empty() => format!("{key}: []\n"),
        FieldValue::List(items) if flow => {
            let items: Vec<String> = items
                .iter()
                .map(|item| {
                    if plain_safe(item) && !item.contains([',', '[', ']', '{', '}']) {
                        item.clone()
                    } else {
                        serde_json::Value::String(item.clone()).to_string()
                    }
                })
                .collect();
            format!("{key}: [{}]\n", items.join(", "))
        }
        FieldValue::List(items) => {
            let mut out = format!("{key}:\n");
            for item in items {
                out.push_str(&format!("{indent}- {}\n", yaml_scalar(item)));
            }
            out
        }
    }
}

/// Cambia o quita una clave de la cabecera YAML tocando solo sus líneas.
fn patch_yaml(text: &str, key: &str, value: Option<&FieldValue>) -> Result<String> {
    let header = scan_header(text).map_err(unreadable)?;
    if !plain_key(key) {
        return Err(Error::Refused(tr!(
            "«{key}» no es una clave que se pueda editar aquí: edítala en el texto",
            "“{key}” is not a key that can be edited here: edit it in the text"
        )));
    }
    let lines = &header.lines;
    let Some(span) = header.find(key) else {
        let Some(value) = value else {
            return Ok(text.to_string());
        };
        let mut out = lines[..header.close].concat();
        out.push_str(&yaml_lines(key, value, false, "  "));
        out.push_str(&lines[header.close..].concat());
        return Ok(out);
    };
    let mut out = lines[..span.start].concat();
    if let Some(value) = value {
        let first = split_key(bare(lines[span.start])).map_or("", |(_, v)| v);
        let indent = lines[span.start + 1..span.end]
            .iter()
            .map(|l| bare(l))
            .find(|l| list_item(l.trim()))
            .map_or("  ", |l| &l[..l.len() - l.trim_start().len()]);
        out.push_str(&yaml_lines(key, value, first.starts_with('['), indent));
    }
    out.push_str(&lines[span.end..].concat());
    Ok(out)
}

/// Sustituye el cuerpo de un Markdown con cabecera YAML.
fn set_yaml_body(text: &str, body: &str) -> Result<String> {
    let header = scan_header(text).map_err(unreadable)?;
    let mut out = header.lines[..=header.close].concat();
    let rest = header.rest();
    let gap = &rest[..rest.len() - rest.trim_start_matches(['\n', '\r']).len()];
    if !out.ends_with('\n') && !body.is_empty() {
        out.push('\n');
    }
    if gap.is_empty() && !body.is_empty() && rest.trim().is_empty() {
        // Sin cuerpo previo: una línea en blanco entre la cabecera y el texto.
        out.push('\n');
    } else {
        out.push_str(gap);
    }
    out.push_str(body);
    Ok(out)
}

// ------------------------------------------------------------------ TOML

/// Línea (desde 1) de un error de `toml_edit`.
fn toml_error(text: &str, err: &toml_edit::TomlError) -> FieldError {
    let offset = err.span().map_or(0, |s| s.start).min(text.len());
    FieldError {
        line: text[..offset].matches('\n').count() + 1,
        message: err.message().trim().to_string(),
    }
}

/// Valor JSON de un valor TOML de primer nivel, si la vista lo sabe representar.
fn toml_json(value: &toml_edit::Value) -> Option<serde_json::Value> {
    use toml_edit::Value;
    Some(match value {
        Value::String(s) => serde_json::Value::String(s.value().clone()),
        Value::Integer(n) => serde_json::Value::from(*n.value()),
        Value::Float(f) => serde_json::Value::Number(serde_json::Number::from_f64(*f.value())?),
        Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
        Value::Array(items) => serde_json::Value::from(
            items
                .iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()?,
        ),
        Value::Datetime(_) | Value::InlineTable(_) => return None,
    })
}

/// Campos y cuerpo de un archivo TOML.
fn toml_fields(body_key: Option<&str>, text: &str) -> FieldsReport {
    let doc = match text.parse::<toml_edit::DocumentMut>() {
        Ok(doc) => doc,
        Err(err) => {
            return FieldsReport {
                values: serde_json::Map::new(),
                body: String::new(),
                error: Some(toml_error(text, &err)),
            };
        }
    };
    let values = doc
        .iter()
        .filter(|(k, _)| Some(*k) != body_key)
        .filter_map(|(k, item)| Some((k.to_string(), toml_json(item.as_value()?)?)))
        .collect();
    let body = body_key
        .and_then(|k| doc.get(k))
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .to_string();
    FieldsReport {
        values,
        body,
        error: None,
    }
}

/// Valor TOML de un campo.
fn toml_value(value: &FieldValue) -> Result<toml_edit::Value> {
    Ok(match value {
        FieldValue::Bool(flag) => toml_edit::Value::from(*flag),
        FieldValue::Text(text) => toml_edit::Value::from(text.as_str()),
        FieldValue::List(items) => {
            toml_edit::Value::Array(items.iter().map(String::as_str).collect())
        }
        FieldValue::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(int), _) => toml_edit::Value::from(int),
            (None, Some(float)) => toml_edit::Value::from(float),
            (None, None) => {
                return Err(Error::Refused(tr!(
                    "{number} no se puede escribir en TOML",
                    "{number} cannot be written in TOML"
                )));
            }
        },
    })
}

/// Cambia o quita una clave de primer nivel de un TOML conservando el resto (y el
/// comentario que siga al valor).
fn patch_toml(text: &str, key: &str, value: Option<&FieldValue>) -> Result<String> {
    let mut doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|err| unreadable(toml_error(text, &err)))?;
    if key.trim().is_empty() {
        return Err(Error::Refused(
            pick("la clave no puede estar vacía", "the key cannot be empty").into(),
        ));
    }
    if doc.get(key).is_some_and(|item| !item.is_value()) {
        return Err(Error::Refused(tr!(
            "«{key}» es una tabla: edítala en el texto",
            "“{key}” is a table: edit it in the text"
        )));
    }
    match value {
        None => {
            doc.remove(key);
        }
        Some(value) => {
            let mut next = toml_value(value)?;
            match doc.get_mut(key).and_then(|item| item.as_value_mut()) {
                Some(old) => {
                    *next.decor_mut() = old.decor().clone();
                    *old = next;
                }
                None => {
                    doc.insert(key, toml_edit::Item::Value(next));
                }
            }
        }
    }
    Ok(doc.to_string())
}

// ------------------------------------------------------------------ guardado

/// Problema del texto nuevo de un archivo de la pieza, con las reglas con que se carga.
fn file_problem(kind: PieceKind, name: &str, file: &PieceFile, text: &str) -> Option<String> {
    if file.format == FileFormat::Frontmatter
        && let Err(error) = scan_header(text)
    {
        return Some(unreadable(error).to_string());
    }
    match (kind, file.id.as_str()) {
        (PieceKind::Agent, "claude") => {
            crate::subagent::native_problem(Provider::Claude, name, text)
        }
        (PieceKind::Agent, "codex") => crate::subagent::native_problem(Provider::Codex, name, text),
        (PieceKind::Agent, "agent") => {
            crate::actions::piece_problem::<layer::Agent>(name, "agent.toml", text)
        }
        (PieceKind::Mcp, _) => crate::actions::piece_problem::<layer::Mcp>(name, &file.label, text),
        (PieceKind::Hook, "hook") => {
            crate::actions::piece_problem::<layer::Hook>(name, "hook.toml", text)
        }
        (PieceKind::Skill, "skill") => crate::actions::manifest_problem(name, text).or_else(|| {
            library::manifest_from_text(text)
                .ok()
                .filter(|(_, d)| d.chars().count() > MAX_SKILL_DESCRIPTION)
                .map(|_| {
                    tr!(
                        "la descripción supera los {MAX_SKILL_DESCRIPTION} caracteres",
                        "the description is longer than {MAX_SKILL_DESCRIPTION} characters"
                    )
                })
        }),
        _ => None,
    }
}

/// Un archivo que se va a escribir: ruta, texto anterior y texto nuevo.
struct Pending {
    path: PathBuf,
    before: String,
    after: String,
    live: bool,
}

/// Escribe todos los archivos o ninguno: si uno falla, restaura los ya escritos.
fn write_all(pending: &[Pending]) -> Result<()> {
    for (index, file) in pending.iter().enumerate() {
        if let Err(err) = write_atomic(&file.path, file.after.as_bytes()) {
            for done in pending[..index].iter().rev() {
                // Si la restauración también falla, el error original es el relevante y
                // el respaldo conserva el texto anterior.
                let _ = write_atomic(&done.path, done.before.as_bytes());
            }
            return Err(err);
        }
    }
    Ok(())
}

/// Guardado preparado: todo validado, nada escrito todavía (ver [`prepare`] y [`commit`]).
pub struct Prepared {
    kind: PieceKind,
    name: String,
    catalog_root: PathBuf,
    source: Source,
    policy: bool,
    force: bool,
    pending: Vec<Pending>,
    changed: Vec<String>,
}

impl Prepared {
    /// Resultado inmediato si no hay que escribir porque algún archivo cambió desde que se
    /// leyó y no se pidió `force`.
    pub fn stale(&self) -> Option<PieceSaveOutcome> {
        (!self.changed.is_empty() && !self.force).then(|| PieceSaveOutcome {
            changed: self.changed.clone(),
            ..PieceSaveOutcome::default()
        })
    }
}

/// Valida un guardado sin escribir nada: la pieza no es de solo lectura en `target`, cada id
/// es un archivo editable de la pieza (sin repetirse), cada texto es válido y cada archivo está
/// dentro del catálogo. Anota los archivos cuya huella no coincide con `expected_hash`.
///
/// # Errors
/// Se niega si la pieza es de solo lectura, un id no es de la pieza, se repite o un archivo
/// no es válido.
pub fn prepare(
    paths: &Paths,
    target: &str,
    kind: PieceKind,
    name: &str,
    writes: &[PieceWrite],
    force: bool,
) -> Result<Prepared> {
    let located = locate(paths, target, kind, name)?;
    if let Some(reason) = &located.readonly_reason {
        return Err(Error::Refused(tr!(
            "«{name}» es de solo lectura aquí: {reason}",
            "“{name}” is read-only here: {reason}"
        )));
    }
    let files = piece_files(paths, &located, kind, name)?;
    let mut changed = Vec::new();
    let mut pending = Vec::new();
    for (index, write) in writes.iter().enumerate() {
        if writes[..index].iter().any(|w| w.id == write.id) {
            return Err(Error::Refused(tr!(
                "«{}» aparece dos veces en el guardado",
                "“{}” appears twice in the save",
                write.id
            )));
        }
        let file = files.iter().find(|f| f.id == write.id).ok_or_else(|| {
            Error::Refused(tr!(
                "«{}» no es un archivo de «{name}»",
                "“{}” is not a file of “{name}”",
                write.id
            ))
        })?;
        if !file.editable {
            return Err(Error::Refused(tr!(
                "«{}» es de solo lectura",
                "“{}” is read-only",
                file.label
            )));
        }
        if crate::fsutil::safe_relative(&file.path, &located.catalog.root).is_none() {
            return Err(Error::Refused(tr!(
                "«{}» está fuera del catálogo: no se guarda",
                "“{}” is outside the catalog: it is not saved",
                file.label
            )));
        }
        if let Some(problem) = file_problem(kind, name, file, &write.text) {
            return Err(Error::Refused(tr!(
                "«{}» no es válido: {problem}",
                "“{}” is not valid: {problem}",
                file.label
            )));
        }
        if file.hash != write.expected_hash {
            changed.push(write.id.clone());
        }
        if file.text != write.text {
            pending.push(Pending {
                path: file.path.clone(),
                before: file.text.clone(),
                after: write.text.clone(),
                live: file.live,
            });
        }
    }
    Ok(Prepared {
        kind,
        name: name.to_string(),
        catalog_root: located.catalog.root.clone(),
        source: located.source,
        policy: located.policy,
        force,
        pending,
        changed,
    })
}

/// Respaldos `piece-*` que se conservan.
const PIECE_BACKUPS_KEPT: usize = 20;

/// Escribe un guardado preparado. Justo antes vuelve a comparar cada archivo con lo leído (si
/// cambió y no hay `force`, no escribe nada); respalda en privado (0700/0600) lo que
/// sobrescribe, escribe todo o nada, ejecuta `after` (la composición) y, si falla, restaura.
/// Los fallos posteriores (índice de la biblioteca, versión de la política) son avisos.
///
/// # Errors
/// Devuelve error si no se puede respaldar o escribir, o si `after` falla (con los archivos
/// restaurados).
pub fn commit(
    paths: &Paths,
    prepared: Prepared,
    after: impl FnOnce() -> Result<()>,
) -> Result<PieceSaveOutcome> {
    if let Some(stale) = prepared.stale() {
        return Ok(stale);
    }
    let Prepared {
        kind,
        name,
        catalog_root,
        source,
        policy,
        force,
        pending,
        changed,
    } = prepared;
    // Segunda comprobación, justo antes de escribir: si otro guardado (otra ventana, el CLI)
    // cambió un archivo desde que se preparó, no se pisa sin `force`.
    if !force {
        let moved: Vec<String> = pending
            .iter()
            .filter(|p| std::fs::read_to_string(&p.path).ok().as_deref() != Some(p.before.as_str()))
            .map(|p| p.path.display().to_string())
            .collect();
        if !moved.is_empty() {
            return Ok(PieceSaveOutcome {
                changed: moved,
                ..PieceSaveOutcome::default()
            });
        }
    }
    let mut outcome = PieceSaveOutcome {
        saved: true,
        changed,
        live: pending.iter().any(|p| p.live),
        ..PieceSaveOutcome::default()
    };
    if pending.is_empty() {
        after()?;
        return Ok(outcome);
    }

    let backups = paths.backups_dir();
    crate::fsutil::private_dir(&backups)?;
    let dir = unique_dir(&backups, "piece")?;
    crate::fsutil::private_dir(&dir)?;
    for file in &pending {
        let relative =
            crate::fsutil::safe_relative(&file.path, &catalog_root).ok_or_else(|| {
                Error::Refused(tr!(
                    "{} está fuera del catálogo: no se respalda ni se guarda",
                    "{} is outside the catalog: it is not backed up or saved",
                    file.path.display()
                ))
            })?;
        crate::fsutil::write_private(&dir.join(relative), file.before.as_bytes())?;
    }
    outcome.backup = Some(dir);
    prune_backups(&backups);

    let archive = policy && source == Source::Corporate;
    if archive {
        history::archive(paths, history::Reason::Snapshot, None)?;
    }
    write_all(&pending)?;
    // Lo que va junto con los archivos (la composición del perfil): si falla, los archivos
    // vuelven a su versión anterior para que el guardado sea todo o nada.
    if let Err(err) = after() {
        for file in pending.iter().rev() {
            let _ = write_atomic(&file.path, file.before.as_bytes());
        }
        return Err(err);
    }
    if kind == PieceKind::Skill {
        let scope = match source {
            Source::Own => Scope::Personal,
            Source::Corporate => Scope::Corporate,
        };
        if let Err(err) = library::refresh_skill(paths, scope, &name) {
            outcome.warnings.push(tr!(
                "No se actualizó el índice de la biblioteca: {err}",
                "The library index was not updated: {err}"
            ));
        }
    }
    if archive {
        match history::archive(
            paths,
            history::Reason::Save,
            Some(pick("vista de pieza", "piece view")),
        ) {
            Ok(entry) => outcome.policy_archived = entry.is_some(),
            Err(err) => outcome.warnings.push(tr!(
                "No se archivó la versión de la política: {err}",
                "The policy version was not archived: {err}"
            )),
        }
    }
    Ok(outcome)
}

/// Borra los respaldos `piece-*` más antiguos y conserva [`PIECE_BACKUPS_KEPT`]. Un fallo al
/// borrar no impide guardar: se reintenta en el siguiente guardado.
fn prune_backups(backups: &Path) {
    let Ok(entries) = std::fs::read_dir(backups) else {
        return;
    };
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("piece-"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if dirs.len() <= PIECE_BACKUPS_KEPT {
        return;
    }
    dirs.sort();
    for (_, dir) in &dirs[..dirs.len() - PIECE_BACKUPS_KEPT] {
        let _ = crate::fsutil::remove_dir_if_exists(dir);
    }
}

/// Guarda los archivos de una pieza: [`prepare`] y [`commit`] seguidos.
///
/// Los archivos cuyo texto nuevo es igual al del disco no se tocan. `after` se ejecuta tras
/// escribir (también si no había archivos que escribir); si falla, se restauran los archivos.
///
/// # Errors
/// Los de [`prepare`] y [`commit`].
pub fn save(
    paths: &Paths,
    target: &str,
    kind: PieceKind,
    name: &str,
    writes: &[PieceWrite],
    force: bool,
    after: impl FnOnce() -> Result<()>,
) -> Result<PieceSaveOutcome> {
    commit(
        paths,
        prepare(paths, target, kind, name, writes, force)?,
        after,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> FieldValue {
        FieldValue::Text(value.into())
    }

    #[test]
    fn yaml_fields_read_values_and_body() {
        let doc = "---\nname: reviewer\n# comentario\ndescription: Revisa\n  diffs.\ntools: [Read, Bash]\nskills:\n- pdf\n- docs\nflag: true\nn: 3\nhooks:\n  Stop: x\n---\n\nCuerpo\n";
        let report = fields(FileFormat::Frontmatter, None, doc);
        assert!(report.error.is_none());
        assert_eq!(
            serde_json::Value::Object(report.values.clone()),
            serde_json::json!({
                "name": "reviewer",
                "description": "Revisa diffs.",
                "tools": ["Read", "Bash"],
                "skills": ["pdf", "docs"],
                "flag": true,
                "n": 3
            })
        );
        let keys: Vec<&String> = report.values.keys().collect();
        assert_eq!(keys[0], "name", "conserva el orden del archivo");
        assert_eq!(report.body, "Cuerpo\n");
    }

    #[test]
    fn yaml_errors_report_their_line() {
        let cases = [
            ("sin cabecera\n", 1, "empezar por"),
            ("---\nname: x\n", 1, "no se cierra"),
            ("---\nname: x\nesto no\n---\n", 3, "clave: valor"),
            ("---\n- suelto\n---\n", 2, "lista sin clave"),
            ("---\nname: x\nname: y\n---\n", 3, "repetida"),
            ("---\n  sangrada\n---\n", 2, "sangrada"),
            ("---\na: 1\nb: \"sin cerrar\n---\nCuerpo", 3, "comillas"),
            ("---\nb: 'sin cerrar\n---\n", 2, "comillas"),
            ("---\nb: [a, b\n---\n", 2, "corchetes"),
            ("---\nb: {a: 1\n---\n", 2, "corchetes"),
            ("---\n\"q\": 1\n---\n", 2, "clave: valor"),
        ];
        for (doc, line, message) in cases {
            let report = fields(FileFormat::Frontmatter, None, doc);
            let error = report.error.unwrap_or_else(|| panic!("{doc:?}"));
            assert_eq!(error.line, line, "{doc:?}: {}", error.message);
            assert!(
                error.message.contains(message),
                "{doc:?}: {}",
                error.message
            );
            assert!(report.values.is_empty());
            assert!(patch(FileFormat::Frontmatter, None, doc, "a", None).is_err());
            assert!(set_body(FileFormat::Frontmatter, None, doc, "x").is_err());
        }
        // El cuerpo sigue disponible: tras la cabecera cerrada o el texto entero.
        let report = fields(FileFormat::Frontmatter, None, "---\nmal\n---\n\nCuerpo\n");
        assert_eq!(report.body, "Cuerpo\n");
        let report = fields(FileFormat::Frontmatter, None, "sin cabecera\n");
        assert_eq!(report.body, "sin cabecera\n");
        // Comillas cerradas, escapes y `''` son válidos.
        let ok = "---\na: \"con \\\" dentro\"\nb: 'it''s'\nc: \"varias\n  líneas\"\nd: 'x' # nota\n---\n";
        let report = fields(FileFormat::Frontmatter, None, ok);
        assert!(report.error.is_none(), "{:?}", report.error);
        assert_eq!(report.values["b"], "it's");
        assert!(scan_header("---\nb: 'a''\n---\n").is_err());
    }

    #[test]
    fn yaml_patch_touches_only_the_key_lines() {
        let doc = "---\nname: reviewer\n# se queda\ndescription: Vieja\n  en dos líneas\nunknown: {a: 1}\nskills:\n- pdf\n\ntools: [Read]\n---\nCuerpo\n";
        let next = patch(
            FileFormat::Frontmatter,
            None,
            doc,
            "description",
            Some(&text("Nueva: con dos puntos")),
        )
        .unwrap();
        assert_eq!(
            next,
            "---\nname: reviewer\n# se queda\ndescription: \"Nueva: con dos puntos\"\nunknown: {a: 1}\nskills:\n- pdf\n\ntools: [Read]\n---\nCuerpo\n"
        );
        // Lista en bloque: conserva la sangría de sus elementos.
        let next = patch(
            FileFormat::Frontmatter,
            None,
            &next,
            "skills",
            Some(&FieldValue::List(vec!["pdf".into(), "true".into()])),
        )
        .unwrap();
        assert!(
            next.contains("skills:\n- pdf\n- \"true\"\n\ntools"),
            "{next}"
        );
        // Lista en línea: sigue en línea.
        let next = patch(
            FileFormat::Frontmatter,
            None,
            &next,
            "tools",
            Some(&FieldValue::List(vec![
                "Read".into(),
                "Bash(git, ls)".into(),
            ])),
        )
        .unwrap();
        assert!(
            next.contains("tools: [Read, \"Bash(git, ls)\"]\n---"),
            "{next}"
        );
        // Clave nueva al final de la cabecera; quitar una clave borra sus líneas.
        let next = patch(
            FileFormat::Frontmatter,
            None,
            &next,
            "model",
            Some(&text("sonnet")),
        )
        .unwrap();
        assert!(next.contains("model: sonnet\n---\nCuerpo"), "{next}");
        let next = patch(FileFormat::Frontmatter, None, &next, "skills", None).unwrap();
        assert!(!next.contains("pdf"), "{next}");
        let same = patch(FileFormat::Frontmatter, None, &next, "nada", None).unwrap();
        assert_eq!(same, next);
        // El resultado se vuelve a leer con los valores escritos.
        let report = fields(FileFormat::Frontmatter, None, &next);
        assert!(report.error.is_none(), "{:?}", report.error);
        assert_eq!(report.values["description"], "Nueva: con dos puntos");
        assert_eq!(
            report.values["tools"],
            serde_json::json!(["Read", "Bash(git, ls)"])
        );
        assert_eq!(report.values["model"], "sonnet");
        assert!(!report.values.contains_key("unknown"));
        assert!(next.contains("unknown: {a: 1}"));
        assert!(
            patch(FileFormat::Frontmatter, None, &next, "con espacio", None).is_err(),
            "solo claves simples"
        );
    }

    #[test]
    fn yaml_scalars_are_quoted_when_needed() {
        for plain in ["hola mundo", "sonnet", "a-b", "ruta/x.md", "Revisa diffs."] {
            assert_eq!(yaml_scalar(plain), plain);
        }
        for quoted in [
            "",
            "true",
            "No",
            "3",
            "1.5",
            "- x",
            "a: b",
            "a #b",
            "fin:",
            " x",
            "x ",
            "dos\nlíneas",
            "#x",
            "[a]",
            "{a}",
            "'x'",
            "\"x\"",
            "*x",
            "~",
            "@x",
        ] {
            let out = yaml_scalar(quoted);
            assert!(out.starts_with('"'), "{quoted:?} → {out}");
            let doc = format!("---\nk: {out}\n---\n");
            let report = fields(FileFormat::Frontmatter, None, &doc);
            assert_eq!(report.values["k"], quoted, "{doc}");
        }
        let doc = "---\nk: v\n---\n";
        let next = patch(
            FileFormat::Frontmatter,
            None,
            doc,
            "k",
            Some(&FieldValue::Bool(false)),
        )
        .unwrap();
        assert_eq!(next, "---\nk: false\n---\n");
        let next = patch(
            FileFormat::Frontmatter,
            None,
            doc,
            "k",
            Some(&FieldValue::Number(7.into())),
        )
        .unwrap();
        assert_eq!(next, "---\nk: 7\n---\n");
        let next = patch(
            FileFormat::Frontmatter,
            None,
            doc,
            "k",
            Some(&FieldValue::List(Vec::new())),
        )
        .unwrap();
        assert_eq!(next, "---\nk: []\n---\n");
        let next = patch(
            FileFormat::Frontmatter,
            None,
            doc,
            "nueva",
            Some(&FieldValue::List(vec!["a".into()])),
        )
        .unwrap();
        assert_eq!(next, "---\nk: v\nnueva:\n  - a\n---\n");
    }

    #[test]
    fn yaml_body_is_replaced_and_round_trips() {
        for doc in [
            "---\nname: x\n---\nCuerpo\n",
            "---\nname: x\n---\n\n\nCuerpo",
            "---\nname: x\n---\n",
            "---\nname: x\n---",
        ] {
            let body = fields(FileFormat::Frontmatter, None, doc).body;
            assert_eq!(
                set_body(FileFormat::Frontmatter, None, doc, &body).unwrap(),
                doc,
                "identidad"
            );
        }
        assert_eq!(
            set_body(
                FileFormat::Frontmatter,
                None,
                "---\nname: x\n---\n\nViejo\n",
                "Nuevo\n"
            )
            .unwrap(),
            "---\nname: x\n---\n\nNuevo\n"
        );
        assert_eq!(
            set_body(
                FileFormat::Frontmatter,
                None,
                "---\nname: x\n---\n",
                "Nuevo\n"
            )
            .unwrap(),
            "---\nname: x\n---\n\nNuevo\n"
        );
        assert_eq!(
            set_body(FileFormat::Frontmatter, None, "---\nname: x\n---", "Nuevo").unwrap(),
            "---\nname: x\n---\n\nNuevo"
        );
    }

    #[test]
    fn toml_fields_patch_and_body() {
        let doc = "# Rol de Codex\nname = \"reviewer\" # no cambiar\nmodel = \"o3\"\nn = 2\nratio = 0.5\non = true\ntools = [\"a\", \"b\"]\nmixed = [1, \"a\"]\nwhen = 1979-05-27\ninline = { a = 1 }\ndeveloper_instructions = \"\"\"\nHaz esto.\n\"\"\"\n\n[extra]\nk = 1\n";
        let report = fields(FileFormat::Toml, Some("developer_instructions"), doc);
        assert!(report.error.is_none());
        assert_eq!(
            serde_json::Value::Object(report.values.clone()),
            serde_json::json!({
                "name": "reviewer", "model": "o3", "n": 2, "ratio": 0.5, "on": true,
                "tools": ["a", "b"]
            })
        );
        assert_eq!(report.body, "Haz esto.\n");

        let next = patch(FileFormat::Toml, None, doc, "name", Some(&text("otro"))).unwrap();
        assert!(next.contains("name = \"otro\" # no cambiar\n"), "{next}");
        assert!(next.starts_with("# Rol de Codex\n"), "{next}");
        assert!(next.contains("[extra]\nk = 1"), "{next}");
        let next = patch(FileFormat::Toml, None, &next, "model", None).unwrap();
        assert!(!next.contains("o3"), "{next}");
        let next = patch(
            FileFormat::Toml,
            None,
            &next,
            "effort",
            Some(&FieldValue::List(vec!["x".into()])),
        )
        .unwrap();
        let report = fields(FileFormat::Toml, None, &next);
        assert_eq!(report.values["effort"], serde_json::json!(["x"]));
        assert_eq!(report.body, "", "sin clave de cuerpo");
        for (value, expected) in [
            (FieldValue::Number(4.into()), serde_json::json!(4)),
            (
                FieldValue::Number(serde_json::Number::from_f64(1.5).unwrap()),
                serde_json::json!(1.5),
            ),
            (FieldValue::Bool(false), serde_json::json!(false)),
        ] {
            let next = patch(FileFormat::Toml, None, doc, "n", Some(&value)).unwrap();
            assert_eq!(fields(FileFormat::Toml, None, &next).values["n"], expected);
        }
        assert!(
            patch(FileFormat::Toml, None, doc, "extra", None).is_err(),
            "tabla"
        );
        assert!(patch(FileFormat::Toml, None, doc, " ", None).is_err());

        let next = set_body(
            FileFormat::Toml,
            Some("developer_instructions"),
            doc,
            "Línea 1\nLínea 2\n",
        )
        .unwrap();
        let report = fields(FileFormat::Toml, Some("developer_instructions"), &next);
        assert_eq!(report.body, "Línea 1\nLínea 2\n");
        assert!(next.contains("# Rol de Codex"), "{next}");
        assert!(set_body(FileFormat::Toml, None, doc, "x").is_err());
    }

    #[test]
    fn toml_errors_report_their_line() {
        let doc = "a = 1\nb = \n";
        let report = fields(FileFormat::Toml, Some("a"), doc);
        let error = report.error.unwrap();
        assert_eq!(error.line, 2, "{}", error.message);
        assert!(!error.message.is_empty());
        let err = patch(FileFormat::Toml, None, doc, "a", None).unwrap_err();
        assert!(err.to_string().contains("línea 2"), "{err}");
    }

    #[test]
    fn plain_formats_have_no_header() {
        for format in [FileFormat::Markdown, FileFormat::Script, FileFormat::Text] {
            let report = fields(format, None, "# Hola\n");
            assert_eq!(report.body, "# Hola\n");
            assert!(report.values.is_empty() && report.error.is_none());
            assert_eq!(set_body(format, None, "viejo", "nuevo").unwrap(), "nuevo");
            let err = patch(format, None, "x", "k", None).unwrap_err().to_string();
            assert!(err.contains("no tiene cabecera"), "{err}");
        }
    }

    #[test]
    fn commit_rechecks_the_disk_right_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
        let file = crate::profile::personal_catalog(&paths).instructions_file("base");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "# Antes\n").unwrap();
        let id = crate::profile::create(&paths, "Personal", None).unwrap();
        crate::profile::save_text(
            &paths,
            &id,
            "schema = 2\n[meta]\nname = \"Personal\"\n[orchestrator]\ninstructions = [\"base\"]\n",
        )
        .unwrap();
        let writes = [PieceWrite {
            id: "instructions".into(),
            text: "# Mío\n".into(),
            expected_hash: crate::fsutil::sha256_hex(b"# Antes\n"),
        }];
        // Otro guardado cambia el archivo entre preparar y escribir: no se pisa.
        let prepared =
            prepare(&paths, &id, PieceKind::Instructions, "base", &writes, false).unwrap();
        assert!(prepared.stale().is_none());
        std::fs::write(&file, "# De otra ventana\n").unwrap();
        let outcome = commit(&paths, prepared, || Ok(())).unwrap();
        assert!(!outcome.saved && !outcome.changed.is_empty(), "{outcome:?}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "# De otra ventana\n"
        );
        // Con `force` («Guardar encima») sí se escribe.
        let prepared =
            prepare(&paths, &id, PieceKind::Instructions, "base", &writes, true).unwrap();
        std::fs::write(&file, "# Otra vez\n").unwrap();
        let outcome = commit(&paths, prepared, || Ok(())).unwrap();
        assert!(outcome.saved);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Mío\n");
    }

    #[test]
    fn failing_after_restores_the_written_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
        let catalog = crate::profile::personal_catalog(&paths);
        let file = catalog.instructions_file("base");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "# Antes\n").unwrap();
        let id = crate::profile::create(&paths, "Personal", None).unwrap();
        crate::profile::save_text(
            &paths,
            &id,
            "schema = 2\n[meta]\nname = \"Personal\"\n[orchestrator]\ninstructions = [\"base\"]\n",
        )
        .unwrap();
        let hash = crate::fsutil::sha256_hex(b"# Antes\n");
        let writes = [PieceWrite {
            id: "instructions".into(),
            text: "# Después\n".into(),
            expected_hash: hash,
        }];
        let err = save(
            &paths,
            &id,
            PieceKind::Instructions,
            "base",
            &writes,
            false,
            || Err(Error::Refused("falló el perfil".into())),
        )
        .unwrap_err();
        assert!(err.to_string().contains("falló el perfil"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Antes\n");
    }

    #[test]
    fn write_all_restores_what_it_wrote_when_one_fails() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("a.txt");
        std::fs::write(&first, "antes").unwrap();
        // Una carpeta con contenido no se puede sustituir por un archivo.
        let second = dir.path().join("carpeta");
        std::fs::create_dir_all(second.join("dentro")).unwrap();
        let pending = [
            Pending {
                path: first.clone(),
                before: "antes".into(),
                after: "después".into(),
                live: false,
            },
            Pending {
                path: second,
                before: String::new(),
                after: "x".into(),
                live: false,
            },
        ];
        assert!(write_all(&pending).is_err());
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "antes");
    }

    #[test]
    fn field_values_deserialize_from_json() {
        let parse = |json: &str| serde_json::from_str::<FieldValue>(json);
        assert_eq!(parse("true").unwrap(), FieldValue::Bool(true));
        assert_eq!(parse("3").unwrap(), FieldValue::Number(3.into()));
        assert_eq!(parse("\"x\"").unwrap(), text("x"));
        assert_eq!(
            parse("[\"a\"]").unwrap(),
            FieldValue::List(vec!["a".into()])
        );
        assert!(parse("{\"a\": 1}").is_err());
        assert!(parse("[1]").is_err());
        assert_eq!(
            serde_json::to_value(FileFormat::Frontmatter).unwrap(),
            "frontmatter"
        );
    }
}
