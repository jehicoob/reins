//! Composición de un perfil (esquema 2): qué piezas del catálogo usa, cómo se conectan y
//! quién delega en quién (`docs/spec/19-perfiles-modulares.md`).
//!
//! [`resolve`] convierte una composición en una [`Layer`] completa, cargando las piezas del
//! catálogo; a partir de ahí, combinar, planificar y aplicar funcionan igual que con el
//! esquema 1. [`decompose`] hace lo contrario: guarda las piezas de una capa en el catálogo
//! y devuelve su composición. Sirve para la migración y para guardar desde los formularios.

use crate::i18n::{generated, pick};
use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::error::{Error, Result};
use crate::layer::{
    AssistantSettings, CodexFallback, Contract, Delegation, Effort, EnvVar, Layer, Meta,
    ModelChoice, Privacy, Provider, SecurityPolicy, Skill,
};

/// Observación de [`resolve`] sobre una composición.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Qué pasa.
    pub text: String,
    /// Pieza que no está en el catálogo, si es eso (la validación lo trata como error).
    pub missing: Option<(PieceKind, String)>,
}

impl Note {
    /// Nota de una pieza que no está en el catálogo.
    fn missing(kind: PieceKind, name: &str) -> Note {
        let what = match kind {
            PieceKind::Skill => "skill",
            PieceKind::Agent => pick("subagente", "subagent"),
            PieceKind::Mcp => "MCP",
            PieceKind::Hook => "hook",
            PieceKind::Instructions => pick("instrucciones", "instructions"),
        };
        Note {
            text: tr!(
                "Falta {what} «{name}»: no está en el catálogo y no se instala",
                "{what} “{name}” is missing: it is not in the catalog and is not installed"
            ),
            missing: Some((kind, name.to_string())),
        }
    }
}

/// Versión del esquema de composición.
pub const SCHEMA: u32 = 2;

/// Composición de un perfil personal o corporativo.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    /// Debe ser `2`.
    pub schema: u32,
    /// Providers de destino.
    pub providers: Option<Vec<Provider>>,
    /// Nombre, descripción y versión.
    pub meta: Option<Meta>,
    /// Orquestador: instrucciones, piezas para todos, delegación y modelos.
    #[serde(default)]
    pub orchestrator: Orchestrator,
    /// Subagentes usados y sus conexiones, por nombre.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, AgentUse>,
    /// Delegación (activada y delegar en Codex); los delegados van en el orquestador.
    #[serde(default, skip_serializing_if = "Delegation::is_empty")]
    pub delegation: Delegation,
    /// Ajustes de seguridad.
    #[serde(default, skip_serializing_if = "SecurityPolicy::is_empty")]
    pub security: SecurityPolicy,
    /// Variables de entorno necesarias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvVar>,
    /// Ajustes y reglas del asistente.
    #[serde(default, skip_serializing_if = "AssistantSettings::is_empty")]
    pub assistant: AssistantSettings,
    /// Datos que los clientes envían a sus fabricantes.
    #[serde(default, skip_serializing_if = "Privacy::is_empty")]
    pub privacy: Privacy,
}

/// Lo que recibe el orquestador.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orchestrator {
    /// Bloques de instrucciones del catálogo, en orden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instructions: Vec<String>,
    /// Refuerzo en línea (canal propio en cada cliente, `02-perfil-harness.md`).
    pub inline_instructions: Option<String>,
    /// Skills para todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<PieceRef>,
    /// Servidores MCP para todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<PieceRef>,
    /// Hooks para todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<PieceRef>,
    /// Subagentes en los que delega; ausente, no se gestiona la cadena.
    pub delegates: Option<Vec<String>>,
    /// Modelo y esfuerzo por cliente.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<Provider, ModelChoice>,
}

/// Un subagente usado en el perfil y sus conexiones.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentUse {
    /// De qué catálogo sale (por defecto, el del perfil).
    pub from: Option<Source>,
    /// Providers donde se instala; vacío, todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// Skills que se precargan en él.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<PieceRef>,
    /// Servidores MCP suyos (si no están en el orquestador, solo para él).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<PieceRef>,
    /// Hooks suyos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<PieceRef>,
    /// En quién puede delegar; ausente, no se gestiona; vacío, en nadie.
    pub delegates: Option<Vec<String>>,
    /// Modelo por cliente en este perfil (sustituye al de la pieza).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<Provider, ModelChoice>,
}

/// Catálogo del que sale una pieza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// El del propio perfil (personal) o el del corporativo (en una composición corporativa).
    Own,
    /// El del corporativo activo (desde un perfil personal).
    Corporate,
}

/// Referencia a una pieza: su nombre o una tabla con opciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PieceRef {
    /// Solo el nombre.
    Name(String),
    /// Con opciones.
    Detailed(PieceDetail),
}

/// Referencia con opciones.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceDetail {
    /// Nombre de la pieza.
    pub name: String,
    /// Providers donde se instala; vacío, todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// De qué catálogo sale.
    pub from: Option<Source>,
    /// Solo para MCP exclusivos: qué hacer en Codex.
    pub codex: Option<CodexFallback>,
}

impl PieceRef {
    /// Referencia simple a `name`.
    pub fn named(name: &str) -> Self {
        PieceRef::Name(name.to_string())
    }

    /// Nombre de la pieza.
    pub fn name(&self) -> &str {
        match self {
            PieceRef::Name(name) => name,
            PieceRef::Detailed(d) => &d.name,
        }
    }

    /// Providers declarados (vacío, todos).
    pub fn providers(&self) -> &[Provider] {
        match self {
            PieceRef::Name(_) => &[],
            PieceRef::Detailed(d) => &d.providers,
        }
    }

    /// Catálogo de origen.
    pub fn from(&self) -> Option<Source> {
        match self {
            PieceRef::Name(_) => None,
            PieceRef::Detailed(d) => d.from,
        }
    }

    /// Qué hacer en Codex si es un MCP exclusivo.
    pub fn codex(&self) -> Option<CodexFallback> {
        match self {
            PieceRef::Name(_) => None,
            PieceRef::Detailed(d) => d.codex,
        }
    }

    /// Referencia mínima: el nombre solo, salvo que haya opciones.
    fn build(
        name: &str,
        providers: &[Provider],
        from: Option<Source>,
        codex: Option<CodexFallback>,
    ) -> Self {
        if providers.is_empty() && from.is_none() && codex.is_none() {
            PieceRef::named(name)
        } else {
            PieceRef::Detailed(PieceDetail {
                name: name.to_string(),
                providers: providers.to_vec(),
                from,
                codex,
            })
        }
    }
}

/// Catálogos con los que se resuelve una composición.
#[derive(Debug, Clone)]
pub struct Catalogs<'a> {
    /// El del perfil (personal, o el del propio corporativo).
    pub own: &'a Catalog,
    /// El del corporativo activo, para las referencias `from = "corporate"` de un perfil
    /// personal; `None` si no hay corporativo activo o se resuelve un corporativo.
    pub corporate: Option<&'a Catalog>,
}

impl Catalogs<'_> {
    /// Catálogo de una pieza según su origen. `None` si es corporativa y no hay corporativo
    /// activo.
    fn of(&self, from: Option<Source>) -> Option<&Catalog> {
        match from {
            Some(Source::Corporate) => self.corporate,
            _ => Some(self.own),
        }
    }
}

/// `true` si el texto es una composición (`schema = 2`).
pub fn is_composition(text: &str) -> bool {
    toml::from_str::<toml::Table>(text)
        .ok()
        .and_then(|t| t.get("schema").and_then(|v| v.as_integer()))
        == Some(i64::from(SCHEMA))
}

/// Interpreta el texto de una composición.
///
/// # Errors
/// Devuelve [`Error::Parse`] si no cumple el esquema.
pub fn parse(text: &str, path: &Path) -> Result<Composition> {
    let comp: Composition = toml::from_str(text).map_err(|e| Error::parse(path, e.to_string()))?;
    if comp.schema != SCHEMA {
        return Err(Error::parse(
            path,
            tr!(
                "schema = {} no admitido (se espera {SCHEMA})",
                "schema = {} is not supported ({SCHEMA} expected)",
                comp.schema
            ),
        ));
    }
    if let Some(bad) = comp
        .names()
        .into_iter()
        .find(|n| !crate::layer::is_kebab_case(n))
    {
        return Err(Error::parse(
            path,
            tr!(
                "«{bad}» no es un nombre de pieza válido (kebab-case)",
                "“{bad}” is not a valid piece name (kebab-case)"
            ),
        ));
    }
    Ok(comp)
}

impl Composition {
    /// Todos los nombres de pieza que nombra la composición: se exigen en kebab-case para que
    /// ninguno pueda resolver fuera del catálogo (`../`).
    fn names(&self) -> Vec<&str> {
        let o = &self.orchestrator;
        fn refs(list: &[PieceRef]) -> impl Iterator<Item = &str> {
            list.iter().map(PieceRef::name)
        }
        let mut out: Vec<&str> = o.instructions.iter().map(String::as_str).collect();
        out.extend(refs(&o.skills));
        out.extend(refs(&o.mcp));
        out.extend(refs(&o.hooks));
        out.extend(o.delegates.iter().flatten().map(String::as_str));
        for (name, usage) in &self.agents {
            out.push(name);
            out.extend(refs(&usage.skills));
            out.extend(refs(&usage.mcp));
            out.extend(refs(&usage.hooks));
            out.extend(usage.delegates.iter().flatten().map(String::as_str));
        }
        out
    }
}

/// Se niega si algún nombre de una operación de composición no es kebab-case.
fn check_edit_names(edit: &CompositionEdit) -> Result<()> {
    let names: Vec<&str> = match edit {
        CompositionEdit::Connect { name, to, .. } => std::iter::once(name.as_str())
            .chain(to.as_deref())
            .collect(),
        CompositionEdit::Disconnect { name, from, .. } => std::iter::once(name.as_str())
            .chain(from.as_deref())
            .collect(),
        CompositionEdit::Reorder { agent, names, .. } => names
            .iter()
            .map(String::as_str)
            .chain(agent.as_deref())
            .collect(),
        CompositionEdit::SetProviders { name, .. } | CompositionEdit::SetModel { name, .. } => {
            vec![name.as_str()]
        }
    };
    match names.into_iter().find(|n| !crate::layer::is_kebab_case(n)) {
        Some(bad) => Err(Error::Refused(tr!(
            "«{bad}» no es un nombre de pieza válido (kebab-case)",
            "“{bad}” is not a valid piece name (kebab-case)"
        ))),
        None => Ok(()),
    }
}

/// Serializa una composición como TOML legible.
///
/// # Errors
/// Devuelve error si no se puede serializar.
pub fn to_toml(comp: &Composition) -> Result<String> {
    toml::to_string_pretty(comp).map_err(|e| Error::parse(Path::new("<perfil>"), e.to_string()))
}

/// Convierte una composición en una capa completa cargando sus piezas.
///
/// Las piezas corporativas referenciadas sin corporativo activo no se instalan; quedan
/// anotadas en `notes`, que la validación convierte en avisos.
///
/// # Errors
/// Devuelve error si falta alguna pieza o la capa resultante no es válida.
pub fn resolve(comp: &Composition, catalogs: &Catalogs) -> Result<(Layer, Vec<Note>)> {
    let mut notes = Vec::new();
    let mut missing = Vec::new();
    let mut layer = Layer {
        schema: crate::layer::SCHEMA_VERSION,
        providers: comp.providers.clone(),
        instructions: comp.orchestrator.inline_instructions.clone(),
        meta: comp.meta.clone(),
        orchestrator: comp.orchestrator.models.clone(),
        delegation: Delegation {
            delegates: comp.orchestrator.delegates.clone(),
            ..comp.delegation.clone()
        },
        security: comp.security.clone(),
        env: comp.env.clone(),
        assistant: comp.assistant.clone(),
        privacy: comp.privacy.clone(),
        ..Default::default()
    };
    let broken = |what: &str, name: &str, notes: &mut Vec<Note>| {
        notes.push(Note {
            text: tr!(
                "{what} «{name}» viene del corporativo, pero no hay ninguno activo: no se instala",
                "{what} “{name}” comes from the corporate profile, but none is active: it is \
                 not installed"
            ),
            missing: None,
        });
    };

    for (index, name) in comp.orchestrator.instructions.iter().enumerate() {
        let file = catalogs.own.instructions_file(name);
        if !file.is_file() {
            missing.push(Note::missing(PieceKind::Instructions, name));
            continue;
        }
        if index == 0 {
            layer.instructions_file = Some(file);
        } else {
            layer.extra_instruction_files.push(file);
        }
    }

    // Skills: las del orquestador, y después las de los subagentes que no estén ya.
    let add_skill =
        |piece: &PieceRef, exclusive: bool, layer: &mut Layer, notes: &mut Vec<Note>| {
            if layer.skills.iter().any(|s| s.name == piece.name()) {
                return;
            }
            let Some(catalog) = catalogs.of(piece.from()) else {
                broken(pick("La skill", "The skill"), piece.name(), notes);
                return;
            };
            // Una skill que falta se declara igual: la validación del sistema la señala (y dice si
            // está en cuarentena), como en el esquema 1.
            let dir = catalog.skill_dir(piece.name());
            layer.skills.push(Skill {
                name: piece.name().to_string(),
                path: Some(dir),
                providers: piece.providers().to_vec(),
                exclusive,
            });
        };
    for piece in &comp.orchestrator.skills {
        add_skill(piece, false, &mut layer, &mut notes);
    }
    for usage in comp.agents.values() {
        for piece in &usage.skills {
            add_skill(piece, true, &mut layer, &mut notes);
        }
    }

    // MCP y hooks: los del orquestador son para todos; los que solo usan subagentes, exclusivos.
    for piece in &comp.orchestrator.mcp {
        match catalogs.of(piece.from()) {
            None => broken(pick("El MCP", "The MCP"), piece.name(), &mut notes),
            Some(catalog) => match catalog.load_mcp(piece.name()) {
                Ok(mut mcp) => {
                    mcp.providers = piece.providers().to_vec();
                    layer.mcp.push(mcp);
                }
                Err(_) => missing.push(Note::missing(PieceKind::Mcp, piece.name())),
            },
        }
    }
    for piece in &comp.orchestrator.hooks {
        match catalogs.of(piece.from()) {
            None => broken(pick("El hook", "The hook"), piece.name(), &mut notes),
            Some(catalog) => match catalog.load_hook(piece.name()) {
                Ok(mut hook) => {
                    hook.providers = piece.providers().to_vec();
                    layer.hooks.push(hook);
                }
                Err(_) => missing.push(Note::missing(PieceKind::Hook, piece.name())),
            },
        }
    }
    for usage in comp.agents.values() {
        for piece in &usage.mcp {
            if layer.mcp.iter().any(|m| m.name == piece.name()) {
                continue;
            }
            match catalogs.of(piece.from()) {
                None => broken(pick("El MCP", "The MCP"), piece.name(), &mut notes),
                Some(catalog) => match catalog.load_mcp(piece.name()) {
                    Ok(mut mcp) => {
                        mcp.providers = piece.providers().to_vec();
                        mcp.exclusive = true;
                        mcp.codex_fallback = piece.codex();
                        layer.mcp.push(mcp);
                    }
                    Err(_) => missing.push(Note::missing(PieceKind::Mcp, piece.name())),
                },
            }
        }
        for piece in &usage.hooks {
            if layer.hooks.iter().any(|h| h.name == piece.name()) {
                continue;
            }
            match catalogs.of(piece.from()) {
                None => broken(pick("El hook", "The hook"), piece.name(), &mut notes),
                Some(catalog) => match catalog.load_hook(piece.name()) {
                    Ok(mut hook) => {
                        hook.providers = piece.providers().to_vec();
                        hook.exclusive = true;
                        layer.hooks.push(hook);
                    }
                    Err(_) => missing.push(Note::missing(PieceKind::Hook, piece.name())),
                },
            }
        }
    }

    for (name, usage) in &comp.agents {
        let Some(catalog) = catalogs.of(usage.from) else {
            broken(pick("El subagente", "The subagent"), name, &mut notes);
            continue;
        };
        let mut agent = match catalog.load_agent(name) {
            Ok(agent) => agent,
            Err(_) => {
                missing.push(Note::missing(PieceKind::Agent, name));
                continue;
            }
        };
        agent.providers = usage.providers.clone();
        for (provider, choice) in &usage.models {
            agent.models.insert(*provider, choice.clone());
        }
        let present = |list: &[PieceRef], have: &dyn Fn(&str) -> bool| -> Vec<String> {
            list.iter()
                .map(|p| p.name().to_string())
                .filter(|n| have(n))
                .collect()
        };
        agent.skills = present(&usage.skills, &|n| layer.skills.iter().any(|s| s.name == n));
        agent.mcp = present(&usage.mcp, &|n| layer.mcp.iter().any(|m| m.name == n));
        agent.hooks = present(&usage.hooks, &|n| layer.hooks.iter().any(|h| h.name == n));
        agent.delegates = usage.delegates.clone();
        layer.agents.push(agent);
    }

    notes.extend(missing);
    let problems = crate::layer::check(&layer);
    if !problems.is_empty() {
        return Err(Error::Refused(problems.join("; ")));
    }
    Ok((layer, notes))
}

/// Guarda en `catalog` las piezas de una capa y devuelve su composición.
///
/// - Las skills fuera del catálogo se copian a él (nunca se pisa una distinta).
/// - Los subagentes, MCP, hooks (con sus scripts) e instrucciones se guardan como piezas.
/// - Un MCP con `enabled = false` no entra en la composición: desactivar es quitarlo.
/// - `existing` conserva lo que la capa no expresa: el origen corporativo de un subagente
///   y los modelos que el perfil sustituye.
///
/// # Errors
/// Devuelve error si una pieza no se puede escribir o una skill choca con otra distinta.
pub fn decompose(
    layer: &Layer,
    catalog: &Catalog,
    home: &Path,
    existing: Option<&Composition>,
) -> Result<Composition> {
    let mut comp = Composition {
        schema: SCHEMA,
        providers: layer.providers.clone(),
        meta: layer.meta.clone(),
        delegation: Delegation {
            delegates: None,
            ..layer.delegation.clone()
        },
        security: layer.security.clone(),
        env: layer.env.clone(),
        assistant: layer.assistant.clone(),
        privacy: layer.privacy.clone(),
        ..Default::default()
    };
    comp.orchestrator.models = layer.orchestrator.clone();
    comp.orchestrator.inline_instructions = layer.instructions.clone();
    comp.orchestrator.delegates = layer.delegation.delegates.clone();

    for file in layer
        .instructions_file
        .iter()
        .chain(layer.extra_instruction_files.iter())
    {
        comp.orchestrator
            .instructions
            .push(instruction_piece(catalog, file)?);
    }

    let agent_lists = |pick: &dyn Fn(&crate::layer::Agent) -> &Vec<String>, name: &str| {
        layer
            .agents
            .iter()
            .any(|a| pick(a).iter().any(|n| n == name))
    };
    let corporate_agent = |name: &str| {
        existing
            .and_then(|c| c.agents.get(name))
            .and_then(|u| u.from)
            == Some(Source::Corporate)
    };

    for skill in &layer.skills {
        match &skill.path {
            Some(path) if !catalog.contains(path) => {
                catalog.import_skill(&skill.name, path)?;
            }
            _ => {}
        }
        let only_agents = skill.exclusive && agent_lists(&|a| &a.skills, &skill.name);
        if !only_agents {
            comp.orchestrator.skills.push(PieceRef::build(
                &skill.name,
                &skill.providers,
                None,
                None,
            ));
        }
    }
    for mcp in &layer.mcp {
        catalog.save_mcp(mcp)?;
        if mcp.enabled == Some(false) {
            continue;
        }
        let only_agents = mcp.exclusive && agent_lists(&|a| &a.mcp, &mcp.name);
        if !only_agents {
            comp.orchestrator
                .mcp
                .push(PieceRef::build(&mcp.name, &mcp.providers, None, None));
        }
    }
    for hook in &layer.hooks {
        catalog.save_hook(hook, home)?;
        let only_agents = hook.exclusive && agent_lists(&|a| &a.hooks, &hook.name);
        if !only_agents {
            comp.orchestrator
                .hooks
                .push(PieceRef::build(&hook.name, &hook.providers, None, None));
        }
    }

    for agent in &layer.agents {
        let from_corporate = corporate_agent(&agent.name);
        let previous = existing.and_then(|c| c.agents.get(&agent.name));
        let mut usage = AgentUse {
            from: from_corporate.then_some(Source::Corporate),
            providers: agent.providers.clone(),
            delegates: agent.delegates.clone(),
            ..Default::default()
        };
        if from_corporate {
            usage.models = previous.map(|p| p.models.clone()).unwrap_or_default();
        } else if previous.is_some_and(|p| !p.models.is_empty()) {
            usage.models = agent.models.clone();
            let mut piece = agent.clone();
            if let Ok(stored) = catalog.load_agent(&agent.name) {
                piece.models = stored.models;
            }
            catalog.save_agent(&piece)?;
        } else {
            catalog.save_agent(agent)?;
        }
        let refs =
            |names: &[String], codex: &dyn Fn(&str) -> Option<CodexFallback>| -> Vec<PieceRef> {
                names
                    .iter()
                    .map(|n| PieceRef::build(n, &[], None, codex(n)))
                    .collect()
            };
        usage.skills = refs(&agent.skills, &|_| None);
        usage.mcp = refs(&agent.mcp, &|n| {
            layer
                .mcp
                .iter()
                .find(|m| m.name == n && m.exclusive)
                .and_then(|m| m.codex_fallback)
        });
        usage.hooks = refs(&agent.hooks, &|_| None);
        comp.agents.insert(agent.name.clone(), usage);
    }
    Ok(comp)
}

/// Nombre de la pieza de instrucciones para `file`, copiándolo al catálogo si está fuera.
fn instruction_piece(catalog: &Catalog, file: &Path) -> Result<String> {
    let stem = file
        .file_stem()
        .map(|s| crate::profile::slugify(&s.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "instrucciones".to_string());
    if catalog.contains(file) {
        return Ok(stem);
    }
    let text = std::fs::read_to_string(file).map_err(|e| Error::io(file, e))?;
    let mut name = stem.clone();
    let mut n = 2;
    while let Ok(existing) = std::fs::read_to_string(catalog.instructions_file(&name)) {
        if existing == text {
            return Ok(name);
        }
        name = format!("{stem}-{n}");
        n += 1;
    }
    catalog.save_instructions(&name, &text)?;
    Ok(name)
}

/// Rutas que una composición necesita y no están en el catálogo (para diagnosticar).
pub fn piece_paths(comp: &Composition, catalog: &Catalog) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = comp
        .orchestrator
        .instructions
        .iter()
        .map(|n| catalog.instructions_file(n))
        .collect();
    out.extend(
        comp.orchestrator
            .skills
            .iter()
            .map(|s| catalog.skill_dir(s.name())),
    );
    out.retain(|p| !p.exists());
    out
}

/// Contrato que se aplica a un subagente: el suyo o, si no declara `receives`, los campos
/// habituales.
pub fn effective_contract(contract: &Contract) -> Vec<String> {
    if contract.receives.is_empty() {
        Contract::DEFAULT_RECEIVES
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        contract.receives.clone()
    }
}

/// Tipo de pieza que se conecta en el lienzo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceKind {
    /// Skill.
    Skill,
    /// Subagente.
    Agent,
    /// Servidor MCP.
    Mcp,
    /// Hook.
    Hook,
    /// Bloque de instrucciones.
    Instructions,
}

/// Cambio determinista de una composición (lienzo y «Conectar sin asistente»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum CompositionEdit {
    /// Conecta una pieza al orquestador (`to` ausente) o a un subagente. Un subagente
    /// conectado a otro es una delegación.
    Connect {
        /// Tipo de pieza.
        kind: PieceKind,
        /// Nombre de la pieza.
        name: String,
        /// Subagente de destino; ausente, el orquestador.
        to: Option<String>,
        /// Solo para ese subagente (se retira del orquestador).
        #[serde(default)]
        exclusive: bool,
        /// Para un MCP exclusivo: qué hacer en Codex.
        codex: Option<CodexFallback>,
        /// Pieza del corporativo activo.
        #[serde(default)]
        corporate: bool,
    },
    /// Desconecta una pieza del orquestador (`from` ausente) o de un subagente. Quitar un
    /// subagente del orquestador lo quita del perfil y de toda delegación.
    Disconnect {
        /// Tipo de pieza.
        kind: PieceKind,
        /// Nombre de la pieza.
        name: String,
        /// Subagente de origen; ausente, el orquestador.
        from: Option<String>,
    },
    /// Reordena las instrucciones del orquestador o los delegados de alguien.
    Reorder {
        /// `instructions` o `delegates`.
        list: String,
        /// Subagente cuyos delegados se ordenan; ausente, el orquestador.
        agent: Option<String>,
        /// Nombres en el orden nuevo (los mismos que hay).
        names: Vec<String>,
    },
    /// Clientes de destino de una pieza en este perfil (`docs/spec/20-vista-pieza.md`,
    /// pestaña «En este perfil»). En una skill, un MCP o un hook cambia todas sus
    /// referencias (orquestador y subagentes); en un subagente, su entrada.
    #[serde(rename = "set_providers")]
    SetProviders {
        /// Tipo de pieza (no admite instrucciones: van a todos los clientes).
        kind: PieceKind,
        /// Nombre de la pieza.
        name: String,
        /// Clientes; `None`, todos.
        providers: Option<Vec<Provider>>,
    },
    /// Modelo y esfuerzo que sustituyen a los de la pieza solo en este perfil. Con los dos
    /// ausentes se quita la sustitución. [`crate::edit_composition`] se niega si el
    /// subagente tiene archivo nativo para ese cliente (D2 de la spec 20).
    #[serde(rename = "set_model")]
    SetModel {
        /// Subagente.
        name: String,
        /// Cliente.
        provider: Provider,
        /// Modelo; `None`, el de la pieza.
        model: Option<String>,
        /// Esfuerzo; `None`, el de la pieza.
        effort: Option<Effort>,
    },
}

/// Si una pieza de tipo `kind` puede conectarse a un subagente (`to_agent`) o al
/// orquestador. Devuelve el motivo si no.
pub fn can_connect(kind: PieceKind, to_agent: bool) -> std::result::Result<(), String> {
    match (kind, to_agent) {
        (PieceKind::Instructions, true) => Err(pick(
            "las instrucciones son del orquestador; las de un subagente están en su pieza",
            "the instructions belong to the orchestrator; a subagent's are in its piece",
        )
        .into()),
        _ => Ok(()),
    }
}

impl Composition {
    /// Aplica un cambio determinista.
    ///
    /// # Errors
    /// Se niega si la conexión no está permitida o nombra un subagente que no está.
    pub fn edit(&mut self, edit: &CompositionEdit) -> Result<()> {
        check_edit_names(edit)?;
        match edit {
            CompositionEdit::Connect {
                kind,
                name,
                to,
                exclusive,
                codex,
                corporate,
            } => {
                can_connect(*kind, to.is_some()).map_err(Error::Refused)?;
                let from = corporate.then_some(Source::Corporate);
                let piece = PieceRef::build(name, &[], from, *codex);
                let push = |list: &mut Vec<PieceRef>, piece: PieceRef| {
                    if !list.iter().any(|p| p.name() == piece.name()) {
                        list.push(piece);
                    }
                };
                match (kind, to) {
                    (PieceKind::Instructions, _) => {
                        if !self.orchestrator.instructions.contains(name) {
                            self.orchestrator.instructions.push(name.clone());
                        }
                    }
                    (PieceKind::Agent, None) => {
                        self.agents.entry(name.clone()).or_insert_with(|| AgentUse {
                            from,
                            ..Default::default()
                        });
                        if let Some(list) = self.orchestrator.delegates.as_mut()
                            && !list.contains(name)
                        {
                            list.push(name.clone());
                        }
                    }
                    (PieceKind::Agent, Some(parent)) => {
                        if parent == name {
                            return Err(Error::Refused(
                                pick(
                                    "un subagente no puede delegar en sí mismo",
                                    "a subagent cannot delegate to itself",
                                )
                                .into(),
                            ));
                        }
                        self.agents.entry(name.clone()).or_insert_with(|| AgentUse {
                            from,
                            ..Default::default()
                        });
                        let usage = self.agents.get_mut(parent).ok_or_else(|| {
                            Error::Refused(tr!(
                                "«{parent}» no está en el perfil",
                                "“{parent}” is not in the profile"
                            ))
                        })?;
                        let list = usage.delegates.get_or_insert_with(Vec::new);
                        if !list.contains(name) {
                            list.push(name.clone());
                        }
                    }
                    (kind, None) => {
                        let list = self.orchestrator_list(*kind);
                        push(list, PieceRef::build(name, &[], from, None));
                    }
                    (kind, Some(agent)) => {
                        let usage = self.agents.get_mut(agent).ok_or_else(|| {
                            Error::Refused(tr!(
                                "«{agent}» no está en el perfil",
                                "“{agent}” is not in the profile"
                            ))
                        })?;
                        let list = match kind {
                            PieceKind::Skill => &mut usage.skills,
                            PieceKind::Mcp => &mut usage.mcp,
                            _ => &mut usage.hooks,
                        };
                        push(list, piece);
                        let global = self.orchestrator_list(*kind);
                        if *exclusive {
                            global.retain(|p| p.name() != name);
                        }
                    }
                }
            }
            CompositionEdit::Disconnect { kind, name, from } => match (kind, from) {
                (PieceKind::Instructions, _) => {
                    self.orchestrator.instructions.retain(|n| n != name)
                }
                (PieceKind::Agent, None) => {
                    self.agents.remove(name);
                    if let Some(list) = self.orchestrator.delegates.as_mut() {
                        list.retain(|n| n != name);
                    }
                    for usage in self.agents.values_mut() {
                        if let Some(list) = usage.delegates.as_mut() {
                            list.retain(|n| n != name);
                        }
                    }
                }
                (PieceKind::Agent, Some(parent)) => {
                    if let Some(list) = self
                        .agents
                        .get_mut(parent)
                        .and_then(|u| u.delegates.as_mut())
                    {
                        list.retain(|n| n != name);
                    }
                }
                (kind, None) => self.orchestrator_list(*kind).retain(|p| p.name() != name),
                (kind, Some(agent)) => {
                    if let Some(usage) = self.agents.get_mut(agent) {
                        let list = match kind {
                            PieceKind::Skill => &mut usage.skills,
                            PieceKind::Mcp => &mut usage.mcp,
                            _ => &mut usage.hooks,
                        };
                        list.retain(|p| p.name() != name);
                    }
                }
            },
            CompositionEdit::Reorder { list, agent, names } => {
                let current: &mut Vec<String> = match (list.as_str(), agent) {
                    ("instructions", None) => &mut self.orchestrator.instructions,
                    ("delegates", None) => self.orchestrator.delegates.get_or_insert_with(Vec::new),
                    ("delegates", Some(a)) => self
                        .agents
                        .get_mut(a)
                        .ok_or_else(|| {
                            Error::Refused(tr!(
                                "«{a}» no está en el perfil",
                                "“{a}” is not in the profile"
                            ))
                        })?
                        .delegates
                        .get_or_insert_with(Vec::new),
                    _ => {
                        return Err(Error::Refused(tr!(
                            "no se puede ordenar «{list}»",
                            "“{list}” cannot be reordered"
                        )));
                    }
                };
                let mut sorted_new = names.clone();
                sorted_new.sort();
                let mut sorted_old = current.clone();
                sorted_old.sort();
                if sorted_new != sorted_old {
                    return Err(Error::Refused(
                        pick(
                            "el orden nuevo debe tener los mismos elementos",
                            "the new order must have the same items",
                        )
                        .into(),
                    ));
                }
                *current = names.clone();
            }
            CompositionEdit::SetProviders {
                kind,
                name,
                providers,
            } => self.set_providers(*kind, name, providers.as_deref())?,
            CompositionEdit::SetModel {
                name,
                provider,
                model,
                effort,
            } => {
                let usage = self.agents.get_mut(name).ok_or_else(|| {
                    Error::Refused(tr!(
                        "«{name}» no está en el perfil",
                        "“{name}” is not in the profile"
                    ))
                })?;
                if model.is_none() && effort.is_none() {
                    usage.models.remove(provider);
                } else {
                    usage.models.insert(
                        *provider,
                        ModelChoice {
                            model: model.clone(),
                            effort: *effort,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// Cambia los clientes de destino de una pieza en todas sus referencias.
    ///
    /// # Errors
    /// Se niega con instrucciones, con una lista vacía (para todos se usa `None`) o si la
    /// pieza no está en el perfil.
    fn set_providers(
        &mut self,
        kind: PieceKind,
        name: &str,
        providers: Option<&[Provider]>,
    ) -> Result<()> {
        if providers.is_some_and(<[Provider]>::is_empty) {
            return Err(Error::Refused(
                pick(
                    "elige al menos un cliente (para todos, deja la lista sin fijar)",
                    "choose at least one client (for all of them, leave the list unset)",
                )
                .into(),
            ));
        }
        let providers = providers.unwrap_or_default();
        let absent = || {
            Error::Refused(tr!(
                "«{name}» no está en el perfil",
                "“{name}” is not in the profile"
            ))
        };
        match kind {
            PieceKind::Instructions => Err(Error::Refused(
                pick(
                    "los bloques de instrucciones llegan a todos los clientes del perfil",
                    "instruction blocks reach every client of the profile",
                )
                .into(),
            )),
            PieceKind::Agent => {
                self.agents.get_mut(name).ok_or_else(absent)?.providers = providers.to_vec();
                Ok(())
            }
            kind => {
                let mut found = false;
                let mut update = |list: &mut Vec<PieceRef>| {
                    for piece in list.iter_mut().filter(|p| p.name() == name) {
                        *piece = PieceRef::build(name, providers, piece.from(), piece.codex());
                        found = true;
                    }
                };
                update(self.orchestrator_list(kind));
                for usage in self.agents.values_mut() {
                    update(match kind {
                        PieceKind::Skill => &mut usage.skills,
                        PieceKind::Mcp => &mut usage.mcp,
                        _ => &mut usage.hooks,
                    });
                }
                if found { Ok(()) } else { Err(absent()) }
            }
        }
    }

    /// Lista del orquestador para un tipo de pieza (skills, MCP o hooks).
    fn orchestrator_list(&mut self, kind: PieceKind) -> &mut Vec<PieceRef> {
        match kind {
            PieceKind::Mcp => &mut self.orchestrator.mcp,
            PieceKind::Hook => &mut self.orchestrator.hooks,
            _ => &mut self.orchestrator.skills,
        }
    }
}

/// Sección «Contrato» del archivo de un subagente: qué recibe, qué devuelve y en quién
/// puede delegar. `None` si no declara contrato ni delegación.
pub fn contract_section(
    agent: &crate::layer::Agent,
    effective: &crate::merge::Effective,
) -> Option<String> {
    generated(|| write_contract(agent, effective))
}

fn write_contract(
    agent: &crate::layer::Agent,
    effective: &crate::merge::Effective,
) -> Option<String> {
    if agent.contract.is_none() && agent.delegates.as_ref().is_none_or(|d| d.is_empty()) {
        return None;
    }
    let mut out = String::from(pick(
        "## Contrato (generado por Reins)\n",
        "## Contract (generated by Reins)\n",
    ));
    if let Some(contract) = &agent.contract {
        out.push_str(&tr!(
            "\nRecibes del orquestador: {}. Si falta alguno, pídelo antes de empezar.\n",
            "\nYou receive from the orchestrator: {}. If any is missing, ask for it before \
             starting.\n",
            effective_contract(contract).join(", ")
        ));
        let r = &contract.returns;
        let mut parts = Vec::new();
        if let Some(format) = &r.format {
            parts.push(format!("formato {format}"));
        }
        if !r.statuses.is_empty() {
            parts.push(tr!(
                "un estado entre: {}",
                "one status among: {}",
                r.statuses.join(" | ")
            ));
        }
        if !r.sections.is_empty() {
            parts.push(tr!(
                "las secciones {}",
                "the sections {}",
                r.sections.join(", ")
            ));
        }
        if !parts.is_empty() {
            out.push_str(&tr!(
                "Devuelves {}.\n",
                "You return {}.\n",
                parts.join("; ")
            ));
        }
    }
    match &agent.delegates {
        Some(list) if !list.is_empty() => {
            let described: Vec<String> = list
                .iter()
                .map(|name| {
                    let description = effective
                        .agents
                        .iter()
                        .find(|a| &a.value.name == name)
                        .map(|a| a.value.description.trim().to_string())
                        .unwrap_or_default();
                    if description.is_empty() {
                        format!("- {name}")
                    } else {
                        format!("- {name}: {description}")
                    }
                })
                .collect();
            out.push_str(&tr!(
                "\nPuedes delegar en:\n{}\nNo delegues en otros subagentes.\n",
                "\nYou may delegate to:\n{}\nDo not delegate to other subagents.\n",
                described.join("\n")
            ));
        }
        Some(_) => out.push_str(pick(
            "\nNo delegas en otros subagentes: haz el trabajo y devuelve el resultado.\n",
            "\nYou do not delegate to other subagents: do the work and return the result.\n",
        )),
        None => {}
    }
    Some(out.trim_end().to_string())
}

/// Bloque «Delegación» para las instrucciones del orquestador: en quién delega, cuándo, qué
/// encargo darle y qué respuesta exigir. `None` si la composición no gestiona la delegación
/// ni declara contratos.
pub fn delegation_block(effective: &crate::merge::Effective) -> Option<String> {
    generated(|| write_delegation(effective))
}

fn write_delegation(effective: &crate::merge::Effective) -> Option<String> {
    let managed = effective.delegates.as_ref().map(|d| d.value.clone());
    let with_contract = effective.agents.iter().any(|a| a.value.contract.is_some());
    if managed.is_none() && !with_contract {
        return None;
    }
    let names: Vec<String> = match &managed {
        Some(list) => list.clone(),
        None => effective
            .agents
            .iter()
            .filter(|a| a.value.contract.is_some())
            .map(|a| a.value.name.clone())
            .collect(),
    };
    let mut out = String::from(pick(
        "## Delegación (generado por Reins)\n\n",
        "## Delegation (generated by Reins)\n\n",
    ));
    if managed.is_some() {
        out.push_str(pick(
            "Delega solo en estos subagentes, cuando su descripción encaje con la tarea:\n",
            "Delegate only to these subagents, when their description matches the task:\n",
        ));
    } else {
        out.push_str(pick(
            "Al delegar en estos subagentes, respeta su contrato:\n",
            "When delegating to these subagents, respect their contract:\n",
        ));
    }
    for name in &names {
        let Some(agent) = effective.agents.iter().find(|a| &a.value.name == name) else {
            continue;
        };
        let agent = &agent.value;
        out.push_str(&format!("\n- **{name}**: {}", agent.description.trim()));
        if let Some(contract) = &agent.contract {
            out.push_str(&format!(
                "\n  - Encargo: {}.",
                effective_contract(contract).join(", ")
            ));
            let r = &contract.returns;
            if !r.statuses.is_empty() || !r.sections.is_empty() {
                out.push_str(&tr!(
                    "\n  - Exige la respuesta con estado ({}) y secciones ({}).",
                    "\n  - Require the answer with a status ({}) and sections ({}).",
                    r.statuses.join(" | "),
                    r.sections.join(", ")
                ));
            }
        }
        if let Some(next) = agent.delegates.as_ref().filter(|d| !d.is_empty()) {
            out.push_str(&tr!(
                "\n  - Puede delegar a su vez en: {}.",
                "\n  - It may in turn delegate to: {}.",
                next.join(", ")
            ));
        }
    }
    if managed.is_some() {
        out.push_str(pick(
            "\n\nNo delegues en subagentes que no estén en esta lista.",
            "\n\nDo not delegate to subagents that are not in this list.",
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::{Agent, Hook, Mcp, McpType};

    fn sample(home: &Path) -> Layer {
        let skill = home.join("ext/pdf");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: pdf\ndescription: PDFs\n---\n",
        )
        .unwrap();
        let instructions = home.join("ext/AGENTS.md");
        std::fs::write(&instructions, "# Contrato\n").unwrap();
        Layer {
            schema: 1,
            instructions_file: Some(instructions),
            instructions: Some("Responde en español.".into()),
            skills: vec![Skill {
                name: "pdf".into(),
                path: Some(skill),
                providers: vec![],
                exclusive: false,
            }],
            mcp: vec![
                Mcp {
                    name: "context7".into(),
                    kind: McpType::Http,
                    url: Some("https://mcp.example/mcp".into()),
                    ..Default::default()
                },
                Mcp {
                    name: "stitch".into(),
                    kind: McpType::Http,
                    url: Some("https://stitch.example/mcp".into()),
                    exclusive: true,
                    codex_fallback: Some(CodexFallback::Skip),
                    ..Default::default()
                },
                Mcp {
                    name: "apagado".into(),
                    kind: McpType::Http,
                    url: Some("https://off.example/mcp".into()),
                    enabled: Some(false),
                    ..Default::default()
                },
            ],
            hooks: vec![Hook {
                name: "fmt".into(),
                event: "PostToolUse".into(),
                matcher: None,
                command: "echo hola".into(),
                timeout: None,
                providers: vec![],
                exclusive: false,
            }],
            agents: vec![Agent {
                name: "ui-designer".into(),
                description: "Diseña.".into(),
                instructions: "Diseña interfaces.".into(),
                mcp: vec!["stitch".into()],
                skills: vec!["pdf".into()],
                delegates: Some(vec![]),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn decompose_then_resolve_keeps_the_configuration_inside_the_catalog() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join(".config/reins/catalog"));
        let layer = sample(home.path());
        let comp = decompose(&layer, &catalog, home.path(), None).unwrap();
        let text = to_toml(&comp).unwrap();
        assert!(is_composition(&text), "{text}");
        assert!(!text.contains("/ext/"), "ninguna ruta externa: {text}");
        assert!(!text.contains("apagado"), "desactivar es quitar: {text}");
        let comp = parse(&text, Path::new("p")).unwrap();
        assert_eq!(comp.orchestrator.instructions, vec!["agents"]);
        assert_eq!(
            comp.agents["ui-designer"].mcp[0].codex(),
            Some(CodexFallback::Skip)
        );

        let (resolved, notes) = resolve(
            &comp,
            &Catalogs {
                own: &catalog,
                corporate: None,
            },
        )
        .unwrap();
        assert!(notes.is_empty());
        assert!(catalog.contains(resolved.skills[0].path.as_ref().unwrap()));
        assert!(catalog.contains(resolved.instructions_file.as_ref().unwrap()));
        let stitch = resolved.mcp.iter().find(|m| m.name == "stitch").unwrap();
        assert!(stitch.exclusive);
        assert!(!resolved.mcp.iter().any(|m| m.name == "apagado"));
        let agent = &resolved.agents[0];
        assert_eq!(agent.mcp, vec!["stitch"]);
        assert_eq!(agent.delegates, Some(vec![]));
        assert_eq!(
            resolved.instructions.as_deref(),
            Some("Responde en español.")
        );
    }

    #[test]
    fn deterministic_edits_connect_disconnect_and_reorder() {
        let mut comp = parse(
            "schema = 2\n[orchestrator]\nmcp = [\"stitch\"]\ndelegates = [\"ui\"]\n[agents.ui]\n",
            Path::new("p"),
        )
        .unwrap();
        comp.edit(&CompositionEdit::Connect {
            kind: PieceKind::Mcp,
            name: "stitch".into(),
            to: Some("ui".into()),
            exclusive: true,
            codex: Some(CodexFallback::Global),
            corporate: false,
        })
        .unwrap();
        assert!(
            comp.orchestrator.mcp.is_empty(),
            "exclusivo: sale del orquestador"
        );
        assert_eq!(
            comp.agents["ui"].mcp[0].codex(),
            Some(CodexFallback::Global)
        );
        comp.edit(&CompositionEdit::Connect {
            kind: PieceKind::Agent,
            name: "tester".into(),
            to: Some("ui".into()),
            exclusive: false,
            codex: None,
            corporate: false,
        })
        .unwrap();
        assert_eq!(
            comp.agents["ui"].delegates,
            Some(vec!["tester".to_string()])
        );
        assert!(comp.agents.contains_key("tester"));
        assert!(
            comp.edit(&CompositionEdit::Connect {
                kind: PieceKind::Instructions,
                name: "x".into(),
                to: Some("ui".into()),
                exclusive: false,
                codex: None,
                corporate: false,
            })
            .is_err()
        );
        comp.edit(&CompositionEdit::Disconnect {
            kind: PieceKind::Agent,
            name: "tester".into(),
            from: None,
        })
        .unwrap();
        assert_eq!(comp.agents["ui"].delegates, Some(vec![]));
        assert!(
            comp.edit(&CompositionEdit::Reorder {
                list: "delegates".into(),
                agent: None,
                names: vec!["otro".into()],
            })
            .is_err()
        );
    }

    #[test]
    fn missing_pieces_and_corporate_references_are_reported() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        let comp = parse(
            "schema = 2\n[orchestrator]\nskills = [\"no-existe\"]\n",
            Path::new("p"),
        )
        .unwrap();
        // La skill que falta se declara igual (la validación del sistema la señala).
        let catalogs = Catalogs {
            own: &catalog,
            corporate: None,
        };
        let (layer, notes) = resolve(&comp, &catalogs).unwrap();
        assert_eq!(layer.skills[0].name, "no-existe");
        assert!(notes.is_empty());
        let ghost = parse("schema = 2\n[agents.fantasma]\n", Path::new("p")).unwrap();
        let (_, notes) = resolve(&ghost, &catalogs).unwrap();
        assert_eq!(
            notes[0].missing,
            Some((PieceKind::Agent, "fantasma".into())),
            "{notes:?}"
        );

        let comp = parse(
            "schema = 2\n[agents.security]\nfrom = \"corporate\"\n",
            Path::new("p"),
        )
        .unwrap();
        let (layer, notes) = resolve(
            &comp,
            &Catalogs {
                own: &catalog,
                corporate: None,
            },
        )
        .unwrap();
        assert!(layer.agents.is_empty());
        assert!(notes[0].text.contains("no hay ninguno activo"));
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn parse_rejects_other_schemas_and_detects_compositions() {
        let err = parse("schema = 1\n", Path::new("p.toml")).unwrap_err();
        assert!(err.to_string().contains("schema = 1 no admitido"), "{err}");
        assert!(parse("schema = 2\ndesconocido = 1\n", Path::new("p")).is_err());
        assert!(!is_composition("schema = 1\n"));
        assert!(!is_composition("no es toml ="));
        assert!(is_composition("schema = 2\n"));
    }

    #[test]
    fn resolve_reports_missing_and_orphan_corporate_pieces() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        put(&catalog.instructions_file("base"), "# Base\n");
        put(&catalog.instructions_file("extra"), "# Extra\n");
        put(
            &catalog.mcp_file("docs"),
            "type = \"http\"\nurl = \"https://d.example/mcp\"\n",
        );
        put(
            &catalog.mcp_file("solo-ui"),
            "type = \"http\"\nurl = \"https://u.example/mcp\"\n",
        );
        put(
            &catalog.hook_dir("fmt").join("hook.toml"),
            "event = \"PostToolUse\"\ncommand = \"echo {dir}/fmt.sh\"\n",
        );
        put(
            &catalog.hook_dir("propio").join("hook.toml"),
            "event = \"Stop\"\ncommand = \"echo\"\n",
        );
        put(
            &catalog.agent_dir("ui").join("agent.toml"),
            "description = \"Diseña.\"\ninstructions = \"i\"\n[models.claude]\nmodel = \"sonnet\"\n",
        );
        let comp = parse(
            r#"schema = 2
[orchestrator]
instructions = ["base", "extra", "falta"]
skills = [{ name = "acme", from = "corporate" }]
mcp = ["docs", "no-mcp", { name = "corp-mcp", from = "corporate" }]
hooks = ["fmt", "no-hook", { name = "corp-hook", from = "corporate" }]
[agents.ui]
skills = [{ name = "acme", from = "corporate" }]
mcp = ["docs", "solo-ui", "no-mcp-ui", { name = "corp-mcp-ui", from = "corporate" }]
hooks = ["fmt", "propio", "no-hook-ui", { name = "corp-hook-ui", from = "corporate" }]
[agents.ui.models.claude]
model = "opus"
"#,
            Path::new("p"),
        )
        .unwrap();
        let (layer, notes) = resolve(
            &comp,
            &Catalogs {
                own: &catalog,
                corporate: None,
            },
        )
        .unwrap();
        assert_eq!(
            layer.instructions_file,
            Some(catalog.instructions_file("base"))
        );
        assert_eq!(
            layer.extra_instruction_files,
            vec![catalog.instructions_file("extra")]
        );
        let hook = layer.hooks.iter().find(|h| h.name == "fmt").unwrap();
        assert!(
            hook.command
                .contains(&catalog.hook_dir("fmt").display().to_string()),
            "{}",
            hook.command
        );
        assert!(!hook.exclusive, "también es del orquestador");
        assert!(
            layer
                .hooks
                .iter()
                .find(|h| h.name == "propio")
                .unwrap()
                .exclusive
        );
        let solo = layer.mcp.iter().find(|m| m.name == "solo-ui").unwrap();
        assert!(solo.exclusive);
        let ui = &layer.agents[0];
        assert_eq!(ui.models[&Provider::Claude].model.as_deref(), Some("opus"));
        assert_eq!(ui.mcp, vec!["docs", "solo-ui"], "solo las piezas presentes");
        assert_eq!(ui.hooks, vec!["fmt", "propio"]);
        assert!(ui.skills.is_empty());
        for expected in [
            "Falta instrucciones «falta»",
            "Falta MCP «no-mcp»",
            "Falta hook «no-hook»",
            "Falta MCP «no-mcp-ui»",
            "Falta hook «no-hook-ui»",
            "La skill «acme» viene del corporativo",
            "El MCP «corp-mcp» viene del corporativo",
            "El hook «corp-hook» viene del corporativo",
            "El MCP «corp-mcp-ui» viene del corporativo",
            "El hook «corp-hook-ui» viene del corporativo",
        ] {
            assert!(
                notes.iter().any(|n| n.text.starts_with(expected)),
                "falta «{expected}» en {notes:#?}"
            );
        }

        // Con corporativo activo, las referencias corporativas se buscan en su catálogo.
        let corp = Catalog::at(home.path().join("corp"));
        put(
            &corp.mcp_file("corp-mcp"),
            "type = \"http\"\nurl = \"https://c.example/mcp\"\n",
        );
        let (layer, notes) = resolve(
            &comp,
            &Catalogs {
                own: &catalog,
                corporate: Some(&corp),
            },
        )
        .unwrap();
        assert!(layer.mcp.iter().any(|m| m.name == "corp-mcp"));
        assert!(layer.skills.iter().any(|s| s.name == "acme"));
        assert!(notes.iter().any(|n| n.text.contains("«corp-hook»")));
    }

    #[test]
    fn resolve_refuses_pieces_that_make_an_invalid_layer() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        put(
            &catalog.hook_dir("raro").join("hook.toml"),
            "event = \"NoExiste\"\ncommand = \"echo\"\n",
        );
        let comp = parse(
            "schema = 2\n[orchestrator]\nhooks = [\"raro\"]\n",
            Path::new("p"),
        )
        .unwrap();
        let err = resolve(
            &comp,
            &Catalogs {
                own: &catalog,
                corporate: None,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("evento desconocido"), "{err}");
    }

    #[test]
    fn decompose_keeps_corporate_origin_and_profile_models() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        put(
            &catalog.agent_dir("propio").join("agent.toml"),
            "description = \"d\"\ninstructions = \"i\"\n[models.claude]\nmodel = \"de-la-pieza\"\n",
        );
        let existing = parse(
            r#"schema = 2
[agents.corp]
from = "corporate"
[agents.corp.models.codex]
model = "gpt-perfil"
[agents.propio.models.claude]
model = "del-perfil"
[agents.nuevo.models.claude]
model = "x"
"#,
            Path::new("p"),
        )
        .unwrap();
        let agent = |name: &str, model: &str| crate::layer::Agent {
            name: name.into(),
            description: "d".into(),
            instructions: "i".into(),
            models: BTreeMap::from([(
                Provider::Claude,
                ModelChoice {
                    model: Some(model.into()),
                    effort: None,
                },
            )]),
            ..Default::default()
        };
        let layer = Layer {
            schema: 1,
            agents: vec![
                agent("corp", "ignorado"),
                agent("propio", "nuevo-del-perfil"),
                agent("nuevo", "primero"),
            ],
            ..Default::default()
        };
        let comp = decompose(&layer, &catalog, home.path(), Some(&existing)).unwrap();
        let corp = &comp.agents["corp"];
        assert_eq!(corp.from, Some(Source::Corporate));
        assert_eq!(
            corp.models[&Provider::Codex].model.as_deref(),
            Some("gpt-perfil"),
            "del corporativo se conservan los modelos del perfil"
        );
        assert!(
            !catalog.agent_dir("corp").exists(),
            "no se copia al catálogo personal"
        );
        let propio = &comp.agents["propio"];
        assert_eq!(
            propio.models[&Provider::Claude].model.as_deref(),
            Some("nuevo-del-perfil")
        );
        // La pieza del catálogo conserva su propio modelo.
        let stored = catalog.load_agent("propio").unwrap();
        assert_eq!(
            stored.models[&Provider::Claude].model.as_deref(),
            Some("de-la-pieza")
        );
        // Sin pieza previa en el catálogo, se guarda con el modelo que trae.
        let nuevo = catalog.load_agent("nuevo").unwrap();
        assert_eq!(
            nuevo.models[&Provider::Claude].model.as_deref(),
            Some("primero")
        );
    }

    #[test]
    fn instruction_pieces_are_named_after_the_file_and_never_overwritten() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        let a = home.path().join("a/Reglas.md");
        let b = home.path().join("b/Reglas.md");
        let c = home.path().join("c/Reglas.md");
        put(&a, "# Uno\n");
        put(&b, "# Dos\n");
        put(&c, "# Uno\n");
        assert_eq!(instruction_piece(&catalog, &a).unwrap(), "reglas");
        assert_eq!(instruction_piece(&catalog, &b).unwrap(), "reglas-2");
        assert_eq!(
            instruction_piece(&catalog, &c).unwrap(),
            "reglas",
            "mismo texto"
        );
        assert_eq!(
            instruction_piece(&catalog, &catalog.instructions_file("reglas-2")).unwrap(),
            "reglas-2",
            "ya en el catálogo"
        );
        // Un nombre sin letras toma el nombre por defecto de `slugify`.
        let odd = home.path().join("x/¡¡.md");
        put(&odd, "# Raro\n");
        assert_eq!(instruction_piece(&catalog, &odd).unwrap(), "perfil");
        // Una ruta sin nombre de archivo cae en «instrucciones».
        assert_eq!(
            instruction_piece(&catalog, &home.path().join("catalog/..")).unwrap(),
            "instrucciones"
        );
        assert!(instruction_piece(&catalog, &home.path().join("no.md")).is_err());

        let comp = parse(
            "schema = 2\n[orchestrator]\ninstructions = [\"reglas\", \"falta\"]\nskills = [\"no-skill\"]\n",
            Path::new("p"),
        )
        .unwrap();
        assert_eq!(
            piece_paths(&comp, &catalog),
            vec![
                catalog.instructions_file("falta"),
                catalog.skill_dir("no-skill")
            ]
        );
    }

    #[test]
    fn edits_cover_every_kind_and_refusal() {
        let mut comp = parse(
            "schema = 2\n[orchestrator]\ndelegates = []\n[agents.ui]\n",
            Path::new("p"),
        )
        .unwrap();
        let connect = |kind, name: &str, to: Option<&str>, corporate| CompositionEdit::Connect {
            kind,
            name: name.into(),
            to: to.map(str::to_string),
            exclusive: false,
            codex: None,
            corporate,
        };
        let disconnect = |kind, name: &str, from: Option<&str>| CompositionEdit::Disconnect {
            kind,
            name: name.into(),
            from: from.map(str::to_string),
        };
        // Instrucciones, sin duplicar.
        comp.edit(&connect(PieceKind::Instructions, "base", None, false))
            .unwrap();
        comp.edit(&connect(PieceKind::Instructions, "base", None, false))
            .unwrap();
        comp.edit(&connect(PieceKind::Instructions, "extra", None, false))
            .unwrap();
        assert_eq!(comp.orchestrator.instructions, vec!["base", "extra"]);
        // Subagente al orquestador: entra en los delegados gestionados.
        comp.edit(&connect(PieceKind::Agent, "qa", None, true))
            .unwrap();
        comp.edit(&connect(PieceKind::Agent, "qa", None, true))
            .unwrap();
        assert_eq!(comp.orchestrator.delegates, Some(vec!["qa".to_string()]));
        assert_eq!(comp.agents["qa"].from, Some(Source::Corporate));
        // Delegaciones: en sí mismo no, en un subagente que no está tampoco.
        let err = comp
            .edit(&connect(PieceKind::Agent, "ui", Some("ui"), false))
            .unwrap_err();
        assert!(err.to_string().contains("sí mismo"), "{err}");
        let err = comp
            .edit(&connect(PieceKind::Agent, "qa", Some("nadie"), false))
            .unwrap_err();
        assert!(err.to_string().contains("«nadie» no está"), "{err}");
        comp.edit(&connect(PieceKind::Agent, "qa", Some("ui"), false))
            .unwrap();
        comp.edit(&connect(PieceKind::Agent, "qa", Some("ui"), false))
            .unwrap();
        assert_eq!(comp.agents["ui"].delegates, Some(vec!["qa".to_string()]));
        // Skills, MCP y hooks en el orquestador y en un subagente.
        for kind in [PieceKind::Skill, PieceKind::Mcp, PieceKind::Hook] {
            comp.edit(&connect(kind, "p", None, true)).unwrap();
            comp.edit(&connect(kind, "p", None, true)).unwrap();
            comp.edit(&connect(kind, "p", Some("ui"), false)).unwrap();
            assert!(
                comp.edit(&connect(kind, "p", Some("nadie"), false))
                    .is_err()
            );
        }
        assert_eq!(
            comp.orchestrator.skills,
            vec![PieceRef::Detailed(PieceDetail {
                name: "p".into(),
                from: Some(Source::Corporate),
                ..Default::default()
            })]
        );
        assert_eq!(comp.orchestrator.hooks.len(), 1);
        let ui = &comp.agents["ui"];
        assert_eq!((ui.skills.len(), ui.mcp.len(), ui.hooks.len()), (1, 1, 1));

        // Reordenar instrucciones y delegados.
        comp.edit(&CompositionEdit::Reorder {
            list: "instructions".into(),
            agent: None,
            names: vec!["extra".into(), "base".into()],
        })
        .unwrap();
        assert_eq!(comp.orchestrator.instructions, vec!["extra", "base"]);
        comp.edit(&CompositionEdit::Reorder {
            list: "delegates".into(),
            agent: Some("ui".into()),
            names: vec!["qa".into()],
        })
        .unwrap();
        assert!(
            comp.edit(&CompositionEdit::Reorder {
                list: "delegates".into(),
                agent: Some("nadie".into()),
                names: vec![],
            })
            .is_err()
        );
        let err = comp
            .edit(&CompositionEdit::Reorder {
                list: "skills".into(),
                agent: None,
                names: vec![],
            })
            .unwrap_err();
        assert!(err.to_string().contains("no se puede ordenar"), "{err}");

        // Desconectar de cada sitio.
        comp.edit(&disconnect(PieceKind::Instructions, "base", None))
            .unwrap();
        assert_eq!(comp.orchestrator.instructions, vec!["extra"]);
        comp.edit(&disconnect(PieceKind::Agent, "qa", Some("ui")))
            .unwrap();
        assert_eq!(comp.agents["ui"].delegates, Some(vec![]));
        comp.edit(&disconnect(PieceKind::Agent, "qa", Some("nadie")))
            .unwrap();
        for kind in [PieceKind::Skill, PieceKind::Mcp, PieceKind::Hook] {
            comp.edit(&disconnect(kind, "p", None)).unwrap();
            comp.edit(&disconnect(kind, "p", Some("ui"))).unwrap();
            comp.edit(&disconnect(kind, "p", Some("nadie"))).unwrap();
        }
        let ui = &comp.agents["ui"];
        assert!(ui.skills.is_empty() && ui.mcp.is_empty() && ui.hooks.is_empty());
        assert!(comp.orchestrator.skills.is_empty() && comp.orchestrator.mcp.is_empty());
        comp.edit(&disconnect(PieceKind::Agent, "qa", None))
            .unwrap();
        assert!(!comp.agents.contains_key("qa"));
        assert_eq!(comp.orchestrator.delegates, Some(vec![]));

        // Sin delegación gestionada: quitar un subagente no toca listas que no existen.
        let mut free = parse("schema = 2\n[agents.a]\n[agents.b]\n", Path::new("p")).unwrap();
        free.edit(&disconnect(PieceKind::Agent, "a", None)).unwrap();
        assert_eq!(free.orchestrator.delegates, None);
        assert_eq!(free.agents["b"].delegates, None);
        assert_eq!(free.agents.len(), 1);
    }

    #[test]
    fn piece_ref_accessors() {
        let named = PieceRef::named("a");
        assert_eq!(named.name(), "a");
        assert!(named.providers().is_empty());
        assert_eq!(named.from(), None);
        assert_eq!(named.codex(), None);
        let detailed = PieceRef::build("b", &[Provider::Codex], None, Some(CodexFallback::Skip));
        assert_eq!(detailed.providers(), &[Provider::Codex]);
        assert_eq!(detailed.codex(), Some(CodexFallback::Skip));
        assert!(can_connect(PieceKind::Instructions, false).is_ok());
    }

    fn effective(text: &str) -> crate::merge::Effective {
        crate::merge::merge(
            None,
            Some(&crate::layer::parse(text, Path::new("p")).unwrap()),
        )
    }

    #[test]
    fn contract_section_variants() {
        let eff = effective(
            r#"schema = 1
[[agents]]
name = "con-contrato"
description = "d"
instructions = "i"
delegates = ["sin-descripcion", "fantasma"]
[agents.contract]
receives = ["objective"]
[[agents]]
name = "sin-descripcion"
description = "se vacía después"
instructions = "i"
delegates = []
[agents.contract.returns]
format = "json"
[[agents]]
name = "libre"
description = "d"
instructions = "i"
[[agents]]
name = "sin-delegacion"
description = "d"
instructions = "i"
[agents.contract.returns]
sections = ["Resultado"]
"#,
        );
        // La validación exige descripción; aquí se simula una vacía tras combinar.
        let mut eff = eff;
        eff.agents[1].value.description = " ".into();
        let a = &eff.agents[0].value;
        let text = contract_section(a, &eff).unwrap();
        assert!(
            text.contains("Recibes del orquestador: objective."),
            "{text}"
        );
        assert!(
            !text.contains("Devuelves"),
            "sin forma de respuesta: {text}"
        );
        assert!(text.contains("- sin-descripcion\n- fantasma"), "{text}");
        let b = &eff.agents[1].value;
        let text = contract_section(b, &eff).unwrap();
        assert!(
            text.contains("objective, scope, known_context"),
            "por defecto: {text}"
        );
        assert!(text.contains("Devuelves formato json."), "{text}");
        assert!(text.contains("No delegas en otros subagentes"), "{text}");
        assert_eq!(contract_section(&eff.agents[2].value, &eff), None);
        let text = contract_section(&eff.agents[3].value, &eff).unwrap();
        assert!(
            text.ends_with("Devuelves las secciones Resultado."),
            "{text}"
        );
    }

    #[test]
    fn delegation_block_variants() {
        // Sin delegación gestionada ni contratos: nada.
        assert_eq!(delegation_block(&effective("schema = 1\n")), None);
        // Solo contratos: se listan los subagentes con contrato.
        let eff = effective(
            r#"schema = 1
[[agents]]
name = "revisor"
description = "Revisa."
instructions = "i"
delegates = ["otro"]
[agents.contract.returns]
statuses = ["completed"]
[[agents]]
name = "otro"
description = "Otro."
instructions = "i"
"#,
        );
        let text = delegation_block(&eff).unwrap();
        assert!(text.contains("respeta su contrato"), "{text}");
        assert!(text.contains("- **revisor**: Revisa."), "{text}");
        assert!(text.contains("estado (completed) y secciones ()"), "{text}");
        assert!(text.contains("Puede delegar a su vez en: otro."), "{text}");
        assert!(!text.contains("**otro**"), "{text}");
        assert!(!text.contains("No delegues en subagentes"), "{text}");
        // Gestionada: un delegado que no existe se omite.
        let eff = effective(
            "schema = 1\n[delegation]\ndelegates = [\"fantasma\", \"a\"]\n[[agents]]\nname = \"a\"\ndescription = \"A.\"\ninstructions = \"i\"\n[agents.contract]\n",
        );
        let text = delegation_block(&eff).unwrap();
        assert!(
            text.contains("- **a**: A.\n  - Encargo: objective"),
            "{text}"
        );
        assert!(!text.contains("fantasma"), "{text}");
        assert!(!text.contains("Exige"), "{text}");
        assert!(text.ends_with("No delegues en subagentes que no estén en esta lista."));
    }
}
