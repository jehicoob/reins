//! Piezas en las dos capas (`docs/spec/19-perfiles-modulares.md`, «Piezas en las dos capas»).
//!
//! Al conectar una pieza a la política se mira si algún perfil personal ya la tiene, y al
//! conectarla a un perfil, si la tiene la política del corporativo activo. El resultado dice
//! si son iguales, qué llega a los clientes (una copia o dos) y qué depende de la pieza en
//! cada perfil, para que la persona decida si quita el duplicado personal.
//!
//! Quitar del perfil retira la referencia, nunca la pieza del catálogo.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalog::Catalog;
use crate::compose::{self, Composition, PieceKind, PieceRef, Source};
use crate::error::{Error, Result};
use crate::layer::Origin;
use crate::paths::Paths;
use crate::profile;

/// Cómo se parece la pieza de la otra capa a la que se conecta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sameness {
    /// Mismo nombre y mismo contenido.
    Identical,
    /// Mismo nombre y contenido distinto.
    Different,
    /// Otro nombre, pero hace lo mismo (misma descripción, mismo destino o mismo texto).
    Similar,
}

/// Un perfil personal que tiene la pieza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileUse {
    /// Identificador del perfil.
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Si es el perfil activo.
    pub active: bool,
    /// Lo que depende de la pieza en ese perfil, en frases cortas.
    pub dependents: Vec<String>,
}

/// La pieza que se conecta ya está, o se parece a una que está, en la otra capa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overlap {
    /// Capa que ya la tiene.
    pub other: Origin,
    /// Nombre de la pieza en la otra capa (distinto del conectado si solo se parece).
    pub name: String,
    /// Cómo se parecen.
    pub sameness: Sameness,
    /// `true` si los clientes acabarían con dos copias (instrucciones, o piezas parecidas con
    /// otro nombre). Con el mismo nombre, el resto de piezas llega una sola vez.
    pub duplicated_in_clients: bool,
    /// Perfiles personales que la tienen (vacío si la otra capa es la política).
    pub profiles: Vec<ProfileUse>,
}

/// Busca la pieza `kind`/`name` en la capa contraria a `target`. `corporate` indica que la
/// pieza sale del catálogo corporativo (en un perfil personal, entonces es una referencia a
/// la del corporativo y no un duplicado).
///
/// # Errors
/// Devuelve error si no se puede leer un perfil o la política.
pub fn check(
    paths: &Paths,
    target: &str,
    kind: PieceKind,
    name: &str,
    corporate: bool,
) -> Result<Vec<Overlap>> {
    let personal = profile::personal_catalog(paths);
    let corporate_catalog = profile::corporate_catalog(paths);
    if target == profile::POLICY_TARGET {
        // La pieza que acabará en la política: la corporativa si ya existe, si no, la personal
        // que se copiará.
        let source = if corporate || piece_path(&corporate_catalog, kind, name).exists() {
            &corporate_catalog
        } else {
            &personal
        };
        let mut found: Vec<Overlap> = Vec::new();
        for summary in profile::list(paths)? {
            let Some(comp) = composition(&profile::load_text(paths, &summary.id)?) else {
                continue;
            };
            for (other, sameness) in matches(&comp, kind, name, source, &personal) {
                let use_ = ProfileUse {
                    id: summary.id.clone(),
                    name: summary.name.clone(),
                    active: summary.active,
                    dependents: dependents(&comp, kind, &other),
                };
                match found
                    .iter_mut()
                    .find(|o| o.name == other && o.sameness == sameness)
                {
                    Some(o) => o.profiles.push(use_),
                    None => found.push(Overlap {
                        other: Origin::Personal,
                        duplicated_in_clients: duplicated(kind, sameness),
                        name: other,
                        sameness,
                        profiles: vec![use_],
                    }),
                }
            }
        }
        return Ok(found);
    }
    // Un perfil personal: solo cuenta la política del corporativo activo.
    if corporate || paths.active_corporate().is_none() {
        return Ok(Vec::new());
    }
    let Some(comp) = profile::load_policy_text(paths)?.and_then(|t| composition(&t)) else {
        return Ok(Vec::new());
    };
    Ok(matches(&comp, kind, name, &personal, &corporate_catalog)
        .into_iter()
        .map(|(other, sameness)| Overlap {
            other: Origin::Corporate,
            duplicated_in_clients: duplicated(kind, sameness),
            name: other,
            sameness,
            profiles: Vec::new(),
        })
        .collect())
}

/// Quita la pieza de un perfil personal sin tocar el catálogo. Las delegaciones de otros
/// subagentes hacia ella se conservan: el corporativo la sigue aportando, y si se desactiva,
/// la comprobación de delegación lo marca.
///
/// # Errors
/// Se niega si el perfil no es una composición; devuelve error si no se puede guardar.
pub fn remove_from_profile(paths: &Paths, id: &str, kind: PieceKind, name: &str) -> Result<()> {
    if id == profile::POLICY_TARGET {
        return Err(Error::Refused(
            pick(
                "solo se quitan duplicados de un perfil personal",
                "duplicates are only removed from a personal profile",
            )
            .into(),
        ));
    }
    let text = profile::load_text(paths, id)?;
    let mut comp = composition(&text).ok_or_else(|| {
        Error::Refused(tr!(
            "el perfil «{id}» aún no está en el formato de composición",
            "the profile “{id}” is not in the composition format yet"
        ))
    })?;
    let keep = |list: &mut Vec<PieceRef>| list.retain(|p| p.name() != name);
    match kind {
        PieceKind::Agent => {
            comp.agents.remove(name);
            if let Some(list) = comp.orchestrator.delegates.as_mut() {
                list.retain(|n| n != name);
            }
        }
        PieceKind::Instructions => comp.orchestrator.instructions.retain(|n| n != name),
        PieceKind::Skill | PieceKind::Mcp | PieceKind::Hook => {
            keep(piece_list(
                &mut comp.orchestrator.skills,
                &mut comp.orchestrator.mcp,
                &mut comp.orchestrator.hooks,
                kind,
            ));
            for usage in comp.agents.values_mut() {
                keep(piece_list(
                    &mut usage.skills,
                    &mut usage.mcp,
                    &mut usage.hooks,
                    kind,
                ));
            }
        }
    }
    profile::save_text(paths, id, &compose::to_toml(&comp)?)
}

/// Lista de skills, MCP o hooks que corresponde a `kind`.
fn piece_list<'a>(
    skills: &'a mut Vec<PieceRef>,
    mcp: &'a mut Vec<PieceRef>,
    hooks: &'a mut Vec<PieceRef>,
    kind: PieceKind,
) -> &'a mut Vec<PieceRef> {
    match kind {
        PieceKind::Skill => skills,
        PieceKind::Mcp => mcp,
        _ => hooks,
    }
}

/// Composición del texto, o `None` si es una capa del esquema 1 o no es válida.
fn composition(text: &str) -> Option<Composition> {
    compose::is_composition(text)
        .then(|| compose::parse(text, Path::new("<perfil>")).ok())
        .flatten()
}

/// Piezas propias de `comp` (no referencias al corporativo) que coinciden con `name` o se le
/// parecen. `source` tiene la pieza que se conecta y `own` es el catálogo de `comp`.
fn matches(
    comp: &Composition,
    kind: PieceKind,
    name: &str,
    source: &Catalog,
    own: &Catalog,
) -> Vec<(String, Sameness)> {
    let mut out = Vec::new();
    for other in own_names(comp, kind) {
        if other == name {
            let same = same_content(
                &piece_path(source, kind, name),
                &piece_path(own, kind, name),
            );
            out.push((
                other,
                if same {
                    Sameness::Identical
                } else {
                    Sameness::Different
                },
            ));
        } else if similar(source, own, kind, name, &other) {
            out.push((other, Sameness::Similar));
        }
    }
    out
}

/// Nombres de las piezas de un tipo que la composición usa de su propio catálogo.
fn own_names(comp: &Composition, kind: PieceKind) -> Vec<String> {
    let own = |p: &PieceRef| p.from() != Some(Source::Corporate);
    let mut names: Vec<String> = match kind {
        PieceKind::Agent => comp
            .agents
            .iter()
            .filter(|(_, u)| u.from != Some(Source::Corporate))
            .map(|(n, _)| n.clone())
            .collect(),
        PieceKind::Instructions => comp.orchestrator.instructions.clone(),
        PieceKind::Skill | PieceKind::Mcp | PieceKind::Hook => {
            let pick = |s: &Vec<PieceRef>, m: &Vec<PieceRef>, h: &Vec<PieceRef>| -> Vec<String> {
                match kind {
                    PieceKind::Skill => s,
                    PieceKind::Mcp => m,
                    _ => h,
                }
                .iter()
                .filter(|p| own(p))
                .map(|p| p.name().to_string())
                .collect()
            };
            let o = &comp.orchestrator;
            let mut all = pick(&o.skills, &o.mcp, &o.hooks);
            for usage in comp.agents.values() {
                all.extend(pick(&usage.skills, &usage.mcp, &usage.hooks));
            }
            all
        }
    };
    names.sort();
    names.dedup();
    names
}

/// `true` si dos piezas con nombres distintos hacen lo mismo: subagentes con la misma
/// descripción, MCP con el mismo destino o instrucciones con el mismo texto.
fn similar(source: &Catalog, own: &Catalog, kind: PieceKind, name: &str, other: &str) -> bool {
    match kind {
        PieceKind::Agent => match (source.load_agent(name), own.load_agent(other)) {
            (Ok(a), Ok(b)) => {
                !a.description.trim().is_empty() && a.description.trim() == b.description.trim()
            }
            _ => false,
        },
        PieceKind::Mcp => match (source.load_mcp(name), own.load_mcp(other)) {
            (Ok(a), Ok(b)) => {
                (a.url.is_some() && a.url == b.url)
                    || (a.command.is_some() && a.command == b.command && a.args == b.args)
            }
            _ => false,
        },
        PieceKind::Instructions => {
            let read = |p: PathBuf| {
                std::fs::read_to_string(p)
                    .ok()
                    .map(|t| t.trim().to_string())
            };
            match (
                read(source.instructions_file(name)),
                read(own.instructions_file(other)),
            ) {
                (Some(a), Some(b)) => !a.is_empty() && a == b,
                _ => false,
            }
        }
        PieceKind::Skill | PieceKind::Hook => false,
    }
}

/// `true` si los clientes recibirían dos copias.
fn duplicated(kind: PieceKind, sameness: Sameness) -> bool {
    kind == PieceKind::Instructions || sameness == Sameness::Similar
}

/// Lo que depende de la pieza `name` en una composición.
fn dependents(comp: &Composition, kind: PieceKind, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    match kind {
        PieceKind::Agent => {
            for (agent, usage) in &comp.agents {
                if usage.delegates.iter().flatten().any(|d| d == name) {
                    out.push(tr!("«{agent}» delega en él", "“{agent}” delegates to it"));
                }
            }
            if let Some(usage) = comp.agents.get(name) {
                let connected: Vec<&str> = usage
                    .skills
                    .iter()
                    .chain(&usage.mcp)
                    .chain(&usage.hooks)
                    .map(PieceRef::name)
                    .collect();
                if !connected.is_empty() {
                    out.push(format!("tiene conectado: {}", connected.join(", ")));
                }
                if usage.delegates.as_ref().is_some_and(|d| !d.is_empty()) {
                    out.push(
                        pick(
                            "delega en otros subagentes",
                            "it delegates to other subagents",
                        )
                        .into(),
                    );
                }
            }
        }
        PieceKind::Skill | PieceKind::Mcp | PieceKind::Hook => {
            for (agent, usage) in &comp.agents {
                let list = match kind {
                    PieceKind::Skill => &usage.skills,
                    PieceKind::Mcp => &usage.mcp,
                    _ => &usage.hooks,
                };
                if list.iter().any(|p| p.name() == name) {
                    out.push(tr!("conectado a «{agent}»", "connected to “{agent}”"));
                }
            }
        }
        PieceKind::Instructions => {}
    }
    out
}

/// Ruta de una pieza en un catálogo (carpeta o archivo, exista o no).
fn piece_path(catalog: &Catalog, kind: PieceKind, name: &str) -> PathBuf {
    match kind {
        PieceKind::Skill => catalog.skill_dir(name),
        PieceKind::Agent => catalog.agent_dir(name),
        PieceKind::Mcp => catalog.mcp_file(name),
        PieceKind::Hook => catalog.hook_dir(name),
        PieceKind::Instructions => catalog.instructions_file(name),
    }
}

/// `true` si dos piezas tienen el mismo contenido. Si una no existe (se copiará de la otra),
/// cuentan como iguales.
fn same_content(a: &Path, b: &Path) -> bool {
    if !a.exists() || !b.exists() || a == b {
        return true;
    }
    if a.is_file() && b.is_file() {
        return std::fs::read(a).ok() == std::fs::read(b).ok();
    }
    let (Ok(fa), Ok(fb)) = (crate::fsutil::list_files(a), crate::fsutil::list_files(b)) else {
        return false;
    };
    let (mut fa, mut fb) = (fa, fb);
    fa.sort();
    fb.sort();
    fa == fb
        && fa
            .iter()
            .all(|f| std::fs::read(a.join(f)).ok() == std::fs::read(b.join(f)).ok())
}
