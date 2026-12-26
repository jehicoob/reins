//! Problemas de la configuración activa y qué se puede hacer con cada uno
//! (`docs/spec/24-resolucion-de-problemas.md`).
//!
//! No sustituye a los detectores (validación, conflictos, plan, variables, «Probar»): los
//! consulta y reúne el resultado con un identificador estable y las acciones que funcionan
//! **ahora**. La interfaz y el CLI solo las dibujan, así que no pueden ofrecer una que el
//! núcleo vaya a rechazar con lo que ya se sabe.

use crate::i18n::pick;
use crate::tr;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value as Json;

use crate::compose::{self, PieceKind};
use crate::error::{Error, Result};
use crate::fsutil::sha256_hex;
use crate::layer::{Origin, Provider};
use crate::merge::Effective;
use crate::paths::Paths;
use crate::plan::{ConflictCause, Op, OpKind, Plan};
use crate::resolve::client_name;
use crate::state::Entry;
use crate::validate::{CODEX_PLUGIN_COMMAND, Cause, Finding, Level};
use crate::verify;
use crate::{Context, adopt, profile};

/// Tipo de problema (spec 24, apartado 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// Falló una operación de Reins, como calcular el plan.
    Operation,
    /// Un archivo de Reins cambió fuera.
    Drift,
    /// El destino ya existe y nunca fue de Reins.
    Unmanaged,
    /// Error que se corrige en el perfil o en una pieza.
    Invalid,
    /// Falta importar, aprobar, instalar o localizar algo.
    Prerequisite,
    /// Dos piezas se pisan.
    Conflict,
    /// El cliente no carga una pieza.
    NotLoaded,
    /// Falta una variable.
    MissingEnv,
    /// Falta un programa.
    MissingCommand,
    /// Hay skills que esperan una decisión.
    Quarantine,
}

impl ProblemKind {
    /// Identificador en el JSON y prefijo del id del problema.
    pub fn id(self) -> &'static str {
        match self {
            ProblemKind::Operation => "operation",
            ProblemKind::Drift => "drift",
            ProblemKind::Unmanaged => "unmanaged",
            ProblemKind::Invalid => "invalid",
            ProblemKind::Prerequisite => "prerequisite",
            ProblemKind::Conflict => "conflict",
            ProblemKind::NotLoaded => "not_loaded",
            ProblemKind::MissingEnv => "missing_env",
            ProblemKind::MissingCommand => "missing_command",
            ProblemKind::Quarantine => "quarantine",
        }
    }
}

/// Papel del agente cuando se le pide ayuda; decide el verbo del botón.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// Propone un cambio.
    Resolve,
    /// Averigua la causa.
    Diagnose,
    /// Ayuda opcional para decidir.
    Help,
}

/// Qué hace una acción. Las que cambian un destino (`take_over`, `remove_anyway`, `claim`)
/// exigen además la huella que devuelve [`compare`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Resolution {
    /// Pide ayuda al asistente con el problema adjunto.
    Ask {
        /// Papel del agente.
        intent: Intent,
    },
    /// Abre una pieza.
    Open {
        /// Nodo del lienzo.
        subject: String,
    },
    /// Abre los ajustes del perfil.
    OpenProfile,
    /// Compara lo que escribe Reins con lo que hay en el disco.
    Compare {
        /// Destino del plan.
        op: String,
    },
    /// Lleva lo del disco a la pieza, como cambios sin guardar.
    KeepDisk {
        /// Nodo de la pieza.
        subject: String,
        /// Cliente cuyo archivo se trae.
        provider: Provider,
    },
    /// Sustituye el cambio externo por la versión de Reins.
    TakeOver {
        /// Destino del plan.
        op: String,
    },
    /// Quita lo que ya no se declara aunque haya cambiado.
    RemoveAnyway {
        /// Destino del plan.
        op: String,
    },
    /// Deja el archivo como está y borra solo el registro de Reins.
    Forget {
        /// Destino del plan.
        op: String,
    },
    /// Usa la versión de Reins en un destino ajeno.
    Claim {
        /// Destino del plan.
        op: String,
    },
    /// Adopta lo que ya existe.
    Adopt {
        /// Elemento de «Adoptar».
        item: String,
    },
    /// No instala la pieza en ese cliente.
    ExcludeClient {
        /// Tipo de pieza.
        piece: PieceKind,
        /// Nombre.
        name: String,
        /// Clientes donde sigue instalándose.
        providers: Vec<Provider>,
    },
    /// Quita la pieza del perfil.
    RemoveFromProfile {
        /// Tipo de pieza.
        piece: PieceKind,
        /// Nombre.
        name: String,
    },
    /// Muestra una ruta en el explorador de archivos.
    Reveal {
        /// Ruta.
        path: PathBuf,
    },
    /// Abre la cuarentena, con una skill a la vista si se indica.
    ReviewLibrary {
        /// Skill.
        name: Option<String>,
    },
    /// Abre la importación de skills.
    Import,
    /// Abre el catálogo.
    OpenCatalog,
    /// Elige otro archivo de instrucciones.
    ChooseFile,
    /// Quita la referencia al archivo de instrucciones.
    RemoveReference,
    /// Vuelve a detectar.
    CheckAgain,
    /// Copia una orden para pegarla en el cliente.
    CopyCommand {
        /// Orden.
        command: String,
    },
    /// Abre documentación oficial (solo las direcciones de [`is_official_doc`]).
    OpenDocs {
        /// Dirección.
        url: String,
    },
    /// Abre «Variables» con esa variable.
    DefineVariable {
        /// Nombre.
        name: String,
    },
    /// Revisa y aplica los cambios pendientes.
    Apply,
    /// Prueba otra vez qué carga el cliente.
    Probe {
        /// Cliente.
        provider: Provider,
    },
}

/// Acción que se ofrece, con su texto fijo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    /// Texto del botón.
    pub label: String,
    /// Qué hace.
    #[serde(flatten)]
    pub run: Resolution,
}

impl From<Resolution> for Action {
    fn from(run: Resolution) -> Self {
        let label = match &run {
            Resolution::Ask { intent } => match intent {
                Intent::Resolve => {
                    pick("Resolver con el asistente", "Resolve with the assistant").into()
                }
                Intent::Diagnose => pick(
                    "Diagnosticar con el asistente",
                    "Diagnose with the assistant",
                )
                .into(),
                Intent::Help => {
                    pick("Pedir ayuda al asistente", "Ask the assistant for help").into()
                }
            },
            Resolution::Open { subject } => match subject.as_str() {
                "instructions" => pick("Abrir instrucciones", "Open instructions").into(),
                "main" => pick("Abrir orquestador", "Open orchestrator").into(),
                other => tr!("Abrir «{}»", "Open “{}”", name_of(other)),
            },
            Resolution::OpenProfile => {
                pick("Abrir ajustes del perfil", "Open profile settings").into()
            }
            Resolution::Compare { .. } => pick("Comparar", "Compare").into(),
            Resolution::KeepDisk { .. } => pick("Conservar el cambio", "Keep the change").into(),
            Resolution::TakeOver { .. } => pick(
                "Sustituir por la versión de Reins",
                "Replace with Reins' version",
            )
            .into(),
            Resolution::RemoveAnyway { .. } => pick(
                "Quitarlo igualmente (con respaldo)",
                "Remove it anyway (with backup)",
            )
            .into(),
            Resolution::Forget { .. } => {
                pick("Dejarlo y no gestionarlo", "Leave it and stop managing it").into()
            }
            Resolution::Claim { .. } => pick("Usar la de Reins", "Use Reins' one").into(),
            Resolution::Adopt { .. } => {
                pick("Usar la que ya existe", "Use the one that already exists").into()
            }
            Resolution::ExcludeClient { providers, .. } => {
                let kept: Vec<&str> = providers.iter().map(|p| client_name(*p)).collect();
                tr!(
                    "Instalar solo en {}",
                    "Install only in {}",
                    kept.join(pick(" y ", " and "))
                )
            }
            Resolution::RemoveFromProfile { .. } => {
                pick("Quitar del perfil", "Remove from the profile").into()
            }
            Resolution::Reveal { .. } => pick("Mostrar en Finder", "Show in Finder").into(),
            Resolution::ReviewLibrary { .. } => {
                pick("Revisar en Biblioteca", "Review in Library").into()
            }
            Resolution::Import => pick("Importar", "Import").into(),
            Resolution::OpenCatalog => pick("Abrir catálogo", "Open catalog").into(),
            Resolution::ChooseFile => pick("Elegir archivo", "Choose file").into(),
            Resolution::RemoveReference => {
                pick("Quitar la referencia", "Remove the reference").into()
            }
            Resolution::CheckAgain => pick("Volver a comprobar", "Check again").into(),
            Resolution::CopyCommand { .. } => pick("Copiar la orden", "Copy the command").into(),
            Resolution::OpenDocs { .. } => {
                pick("Ver cómo se instala", "See how to install it").into()
            }
            Resolution::DefineVariable { .. } => pick("Definir variable", "Define variable").into(),
            Resolution::Apply => pick("Revisar y aplicar", "Review and apply").into(),
            Resolution::Probe { .. } => pick("Probar de nuevo", "Test again").into(),
        };
        Action { label, run }
    }
}

/// Un problema de la configuración activa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Identificador, estable mientras dure el problema.
    pub id: String,
    /// Tipo.
    pub kind: ProblemKind,
    /// `error` impide aplicar; `warning`, no.
    pub level: Level,
    /// Piezas implicadas, como nodos del lienzo (`skill:<n>`, `main`…).
    pub subjects: Vec<String>,
    /// Cliente, si es de uno solo.
    pub provider: Option<Provider>,
    /// Qué pasa.
    pub message: String,
    /// Aclaración: qué hacer si no depende de esta persona o qué causa se conoce.
    pub note: Option<String>,
    /// Petición propuesta al asistente, si se le puede pedir ayuda. La persona la puede cambiar.
    pub request: Option<String>,
    /// Si la pieza es de la política.
    pub corporate: bool,
    /// Lo que se puede hacer ahora, lo principal primero. Nunca está vacío.
    pub actions: Vec<Action>,
}

/// Documentación oficial de los programas conocidos ([`crate::commands`]).
const COMMAND_DOCS: &[(&[&str], &str)] = &[
    (&["bun", "bunx"], "https://bun.sh"),
    (&["cargo"], "https://rustup.rs"),
    (&["deno"], "https://deno.com"),
    (
        &["docker"],
        "https://docs.docker.com/get-started/get-docker/",
    ),
    (&["ffmpeg"], "https://ffmpeg.org"),
    (&["gh"], "https://cli.github.com"),
    (&["go"], "https://go.dev"),
    (&["jq"], "https://jqlang.org"),
    (&["node", "npm", "npx"], "https://nodejs.org"),
    (&["pnpm"], "https://pnpm.io"),
    (&["python", "python3"], "https://www.python.org"),
    (&["uv", "uvx"], "https://docs.astral.sh/uv/"),
    (&["yarn"], "https://yarnpkg.com"),
];

/// Documentación de instalación de un cliente.
fn client_docs(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "https://code.claude.com/docs/en/setup",
        Provider::Codex => "https://developers.openai.com/codex/cli",
    }
}

/// `true` si `url` es una de las direcciones que Reins ofrece abrir: la ventana no abre otras.
pub fn is_official_doc(url: &str) -> bool {
    COMMAND_DOCS.iter().any(|(_, doc)| *doc == url)
        || Provider::ALL.iter().any(|p| client_docs(*p) == url)
}

/// Nombre de la pieza de un nodo (`skill:x` → `x`).
pub(crate) fn name_of(subject: &str) -> &str {
    subject.split_once(':').map_or(subject, |(_, name)| name)
}

/// Nodo del lienzo de un destino del plan o de un uso («MCP docs»), por su etiqueta.
pub(crate) fn subject_of_label(label: &str) -> Option<String> {
    for (prefix, kind) in [
        ("skill ", "skill"),
        ("MCP ", "mcp"),
        ("subagente ", "agent"),
        ("subagent ", "agent"),
        ("hook ", "hook"),
    ] {
        if let Some(rest) = label.strip_prefix(prefix) {
            let name = rest.split(" (").next().unwrap_or(rest).trim();
            return Some(format!("{kind}:{name}"));
        }
    }
    let has = |words: [&str; 2]| words.iter().any(|w| label.contains(w));
    if has(["instrucciones", "instructions"]) {
        Some("instructions".into())
    } else if has(["orquestador", "orchestrator"]) || has(["delegación", "delegation"]) {
        Some("main".into())
    } else {
        None
    }
}

/// Nodo del lienzo del `subject` de un hallazgo (`agents.x`, `delegation`…).
fn subject_of_finding(subject: &str) -> Option<String> {
    let (kind, name) = subject.split_once('.').unwrap_or((subject, ""));
    match kind {
        "agents" => Some(format!("agent:{name}")),
        "skills" => Some(format!("skill:{name}")),
        "mcp" => Some(format!("mcp:{name}")),
        "hooks" => Some(format!("hook:{name}")),
        "delegation" | "orchestrator" => Some("main".into()),
        "instructions" | "instructions_file" => Some("instructions".into()),
        _ => None,
    }
}

/// Tipo y nombre de la pieza de un nodo, si es una pieza con nombre.
fn piece_of(subject: &str) -> Option<(PieceKind, &str)> {
    let (kind, name) = subject.split_once(':')?;
    let kind = match kind {
        "skill" => PieceKind::Skill,
        "agent" => PieceKind::Agent,
        "mcp" => PieceKind::Mcp,
        "hook" => PieceKind::Hook,
        _ => return None,
    };
    Some((kind, name))
}

/// Capa y clientes de una pieza de la configuración efectiva.
fn piece_info(effective: &Effective, subject: &str) -> Option<(Origin, Vec<Provider>)> {
    let (kind, name) = piece_of(subject)?;
    match kind {
        PieceKind::Skill => (effective.skills.iter())
            .find(|s| s.value.name == name)
            .map(|s| (s.origin, s.value.providers.clone())),
        PieceKind::Agent => (effective.agents.iter())
            .find(|a| a.value.name == name)
            .map(|a| (a.origin, a.value.providers.clone())),
        PieceKind::Mcp => (effective.mcp.iter())
            .find(|m| m.value.name == name)
            .map(|m| (m.origin, m.value.providers.clone())),
        PieceKind::Hook => (effective.hooks.iter())
            .find(|h| h.value.name == name)
            .map(|h| (h.origin, h.value.providers.clone())),
        PieceKind::Instructions => None,
    }
}

/// `true` si lo que nombra el nodo lo fija la política.
fn is_corporate(effective: &Effective, subject: &str) -> bool {
    match subject {
        "main" => (effective.delegates.iter().map(|d| d.origin))
            .chain(effective.delegation_enabled.iter().map(|d| d.origin))
            .chain(effective.claude_to_codex.iter().map(|d| d.origin))
            .any(|origin| origin == Origin::Corporate),
        "instructions" => {
            (effective.instructions_files.iter()).any(|f| f.origin == Origin::Corporate)
        }
        other => piece_info(effective, other).is_some_and(|(o, _)| o == Origin::Corporate),
    }
}

/// Lo que hace falta para decidir las acciones.
struct Builder<'a> {
    ctx: &'a Context,
    /// Si se edita la política; desde un perfil, lo que ella fija no se puede cambiar.
    policy: bool,
    /// Si el perfil activo es una composición: solo entonces se quitan piezas por nombre.
    composition: bool,
    /// Elementos que «Adoptar» sabe incorporar; solo se buscan si hay destinos ajenos.
    adoptable: Vec<String>,
}

impl Builder<'_> {
    /// `true` si la persona no puede cambiar eso desde donde está.
    fn locked(&self, corporate: bool) -> bool {
        corporate && !self.policy
    }

    /// Aclaración de lo que es de la política.
    fn policy_note(&self, corporate: bool) -> Option<String> {
        self.locked(corporate).then(|| {
            let name = (self.ctx.layers.corporate.as_ref())
                .and_then(|l| l.meta.as_ref())
                .map_or(pick("corporativa", "corporate"), |m| m.name.as_str());
            tr!(
                "Es de la política «{name}»: el cambio se pide a quien la mantiene.",
                "It belongs to the policy “{name}”: the change is requested from whoever \
                 maintains it."
            )
        })
    }

    /// Acciones para no instalar una pieza en un cliente.
    fn exclude(&self, subject: &str, provider: Provider, out: &mut Vec<Resolution>) {
        let Some((kind, name)) = piece_of(subject) else {
            return;
        };
        let Some((origin, listed)) = piece_info(&self.ctx.effective, subject) else {
            return;
        };
        if origin == Origin::Corporate || self.ctx.layers.active_profile.is_none() {
            return;
        }
        let targets = if listed.is_empty() {
            &self.ctx.providers
        } else {
            &listed
        };
        let providers: Vec<Provider> = (targets.iter().copied())
            .filter(|p| *p != provider)
            .collect();
        if !providers.is_empty() {
            out.push(Resolution::ExcludeClient {
                piece: kind,
                name: name.to_string(),
                providers,
            });
        } else if self.composition {
            out.push(Resolution::RemoveFromProfile {
                piece: kind,
                name: name.to_string(),
            });
        }
    }

    /// Problema de un destino en conflicto.
    fn target(&self, op: &Op) -> Option<Problem> {
        let cause = op.cause.filter(|_| op.op == OpKind::Conflict)?;
        let subject = subject_of_label(&op.label);
        let effective = &self.ctx.effective;
        let corporate = subject
            .as_deref()
            .is_some_and(|s| is_corporate(effective, s));
        let owned = self.ctx.state.entries.contains_key(&op.id);
        let client = client_name(op.provider);
        let id = || op.id.clone();
        let mut actions = Vec::new();
        let mut note = None;
        let (kind, message) = match cause {
            ConflictCause::Changed => {
                actions.push(Resolution::Compare { op: id() });
                if let Some(subject) = subject
                    .as_ref()
                    .filter(|s| !self.locked(corporate) && self.literal(s, op.provider))
                {
                    actions.push(Resolution::KeepDisk {
                        subject: subject.clone(),
                        provider: op.provider,
                    });
                }
                actions.push(Resolution::TakeOver { op: id() });
                actions.push(Resolution::Ask {
                    intent: Intent::Help,
                });
                note = self.policy_note(corporate);
                (
                    ProblemKind::Drift,
                    tr!(
                        "{} cambió fuera de Reins en {client}.",
                        "{} changed outside Reins in {client}.",
                        capital(&op.label)
                    ),
                )
            }
            ConflictCause::RemovalChanged => {
                if op.current_sha256.is_some() {
                    actions.push(Resolution::Compare { op: id() });
                    actions.push(Resolution::RemoveAnyway { op: id() });
                }
                actions.push(Resolution::Forget { op: id() });
                actions.push(Resolution::Reveal {
                    path: op.path.clone(),
                });
                (
                    ProblemKind::Drift,
                    tr!(
                        "{} ya no está en tu configuración, pero cambió fuera de Reins en {client} y no se quita solo.",
                        "{} is no longer in your configuration, but it changed outside Reins in \
                         {client} and is not removed on its own.",
                        capital(&op.label)
                    ),
                )
            }
            ConflictCause::Unmanaged => {
                let adopt = subject
                    .as_ref()
                    .filter(|s| !corporate && self.adoptable.contains(s));
                if let Some(item) = adopt {
                    actions.push(Resolution::Adopt { item: item.clone() });
                }
                if op.claim.is_some() {
                    actions.push(Resolution::Compare { op: id() });
                    actions.push(Resolution::Claim { op: id() });
                } else {
                    note = std::fs::read_link(&op.path).ok().map(|to| {
                        tr!(
                            "Es un enlace de otro gestor a {}.",
                            "It is a link from another manager to {}.",
                            to.display()
                        )
                    });
                }
                if let Some(subject) = &subject {
                    self.exclude(subject, op.provider, &mut actions);
                }
                actions.push(Resolution::Reveal {
                    path: op.path.clone(),
                });
                (
                    ProblemKind::Unmanaged,
                    tr!(
                        "{} ya existe en {client} y no lo gestiona Reins.",
                        "{} already exists in {client} and Reins does not manage it.",
                        capital(&op.label)
                    ),
                )
            }
            ConflictCause::OtherManager => {
                actions.push(Resolution::Reveal {
                    path: op.path.clone(),
                });
                if let Some(subject) = &subject {
                    self.exclude(subject, op.provider, &mut actions);
                }
                note = Some(match std::fs::read_link(&op.path) {
                    Ok(to) => tr!("Es un enlace a {}: puede ser de otro gestor y Reins no lo sustituye. Si no lo necesitas, quítalo y vuelve a comprobar.", "It is a link to {}: it may belong to another manager and Reins does not \
                     replace it. If you do not need it, remove it and check again.",
                        to.display()
                    ),
                    Err(_) => pick("Hay un archivo o una carpeta donde Reins pone un enlace. Si no lo necesitas, muévelo y vuelve a comprobar.", "There is a file or a folder where Reins puts a link. If you do not need it, \
                     move it and check again.").into(),
                });
                actions.push(Resolution::CheckAgain);
                if owned {
                    (
                        ProblemKind::Drift,
                        tr!(
                            "{} se sustituyó fuera de Reins en {client}.",
                            "{} was replaced outside Reins in {client}.",
                            capital(&op.label)
                        ),
                    )
                } else {
                    (
                        ProblemKind::Unmanaged,
                        tr!(
                            "{} ya existe en {client} y no lo gestiona Reins.",
                            "{} already exists in {client} and Reins does not manage it.",
                            capital(&op.label)
                        ),
                    )
                }
            }
        };
        Some(Problem {
            id: format!("{}:{}", kind.id(), op.id),
            kind,
            level: Level::Error,
            subjects: subject.into_iter().collect(),
            provider: Some(op.provider),
            message,
            note,
            request: None,
            corporate,
            actions: actions.into_iter().map(Action::from).collect(),
        })
    }

    /// `true` si el archivo de ese subagente llega tal cual al cliente, y por tanto lo que hay
    /// en el disco se puede llevar a la pieza sin perder nada.
    fn literal(&self, subject: &str, provider: Provider) -> bool {
        let effective = &self.ctx.effective;
        let Some((PieceKind::Agent, name)) = piece_of(subject) else {
            return false;
        };
        let Some(agent) = effective.agents.iter().find(|a| a.value.name == name) else {
            return false;
        };
        (agent.value.files.get(&provider)).is_some_and(|file| {
            std::fs::read_to_string(file).is_ok_and(|text| {
                crate::render::native_installed_as_is(
                    file,
                    &text,
                    &agent.value,
                    provider,
                    effective,
                )
            })
        })
    }

    /// Problema de un hallazgo de la validación; los `info` describen límites conocidos.
    fn finding(&self, f: &Finding) -> Option<Problem> {
        if f.level == Level::Info {
            return None;
        }
        let mut subjects: Vec<String> = subject_of_finding(&f.subject).into_iter().collect();
        let mut corporate =
            (subjects.first()).is_some_and(|s| is_corporate(&self.ctx.effective, s));
        let open = |subjects: &[String]| match subjects.first() {
            Some(subject) => Resolution::Open {
                subject: subject.clone(),
            },
            None => Resolution::OpenProfile,
        };
        let mut actions = Vec::new();
        let kind = match &f.cause {
            Cause::Invalid => {
                actions.push(Resolution::Ask {
                    intent: Intent::Resolve,
                });
                actions.push(open(&subjects));
                ProblemKind::Invalid
            }
            Cause::Quarantined => {
                actions.push(Resolution::ReviewLibrary {
                    name: subjects.first().map(|s| name_of(s).to_string()),
                });
                ProblemKind::Prerequisite
            }
            Cause::SkillMissing => {
                actions.push(Resolution::Import);
                self.remove(
                    subjects.first().and_then(|s| piece_of(s)),
                    corporate,
                    &mut actions,
                );
                ProblemKind::Prerequisite
            }
            Cause::PieceMissing {
                piece,
                name,
                corporate: from_policy,
            } => {
                corporate = *from_policy;
                actions.push(Resolution::OpenCatalog);
                self.remove(Some((*piece, name)), corporate, &mut actions);
                ProblemKind::Prerequisite
            }
            Cause::FileMissing => {
                subjects = vec!["instructions".into()];
                if self.locked(corporate) {
                    actions.push(Resolution::CheckAgain);
                } else {
                    actions.push(Resolution::ChooseFile);
                    actions.push(Resolution::RemoveReference);
                }
                ProblemKind::Prerequisite
            }
            Cause::ClientMissing { client } => {
                actions.push(Resolution::CheckAgain);
                for provider in Provider::ALL {
                    if client.is_none_or(|c| c == provider) {
                        actions.push(Resolution::OpenDocs {
                            url: client_docs(provider).into(),
                        });
                    }
                }
                ProblemKind::Prerequisite
            }
            Cause::PluginMissing => {
                actions.push(Resolution::CopyCommand {
                    command: CODEX_PLUGIN_COMMAND.into(),
                });
                actions.push(Resolution::CheckAgain);
                ProblemKind::Prerequisite
            }
            Cause::MissingEnv => {
                let name = name_after_dot(&f.subject);
                actions.push(Resolution::DefineVariable { name: name.into() });
                subjects = self.users(
                    (self.ctx.requirements.iter())
                        .find(|r| r.name == name)
                        .map(|r| &r.used_by),
                );
                actions.extend(
                    subjects
                        .iter()
                        .map(|s| Resolution::Open { subject: s.clone() }),
                );
                ProblemKind::MissingEnv
            }
            Cause::MissingCommand => {
                let name = name_after_dot(&f.subject);
                subjects = self.users(
                    (self.ctx.commands.iter())
                        .find(|c| c.name == name)
                        .map(|c| &c.used_by),
                );
                actions.extend(
                    subjects
                        .iter()
                        .map(|s| Resolution::Open { subject: s.clone() }),
                );
                actions.push(Resolution::CheckAgain);
                if let Some((_, url)) = COMMAND_DOCS.iter().find(|(names, _)| names.contains(&name))
                {
                    actions.push(Resolution::OpenDocs {
                        url: (*url).to_string(),
                    });
                }
                ProblemKind::MissingCommand
            }
        };
        let digest = sha256_hex(format!("{:?}{}", f.provider, f.message).as_bytes());
        // `env.X` y `commands.X` ya son únicos; los demás pueden repetirse por pieza.
        let id = match kind {
            ProblemKind::MissingEnv | ProblemKind::MissingCommand => {
                format!("{}:{}", kind.id(), name_after_dot(&f.subject))
            }
            _ => format!("{}:{}:{}", kind.id(), f.subject, &digest[..8]),
        };
        let what = match &f.cause {
            // El mensaje ya nombra la pieza.
            Cause::PieceMissing { .. } => f.message.clone(),
            _ => match (subjects.first(), kind) {
                (_, ProblemKind::MissingEnv | ProblemKind::MissingCommand) => {
                    format!("{}: {}", name_after_dot(&f.subject), f.message)
                }
                (Some(subject), _) if subject.contains(':') => {
                    format!("{}: {}", name_of(subject), f.message)
                }
                _ => f.message.clone(),
            },
        };
        Some(Problem {
            id,
            kind,
            level: f.level,
            subjects,
            provider: f.provider,
            message: what,
            note: self.policy_note(corporate),
            request: None,
            corporate,
            actions: actions.into_iter().map(Action::from).collect(),
        })
    }

    /// Añade «Quitar del perfil» si la persona puede hacerlo.
    fn remove(
        &self,
        piece: Option<(PieceKind, &str)>,
        corporate: bool,
        actions: &mut Vec<Resolution>,
    ) {
        if let Some((piece, name)) = piece
            && !corporate
            && self.composition
        {
            actions.push(Resolution::RemoveFromProfile {
                piece,
                name: name.to_string(),
            });
        }
    }

    /// Nodos de las piezas que usan una variable o un programa.
    fn users(&self, used_by: Option<&Vec<String>>) -> Vec<String> {
        used_by
            .into_iter()
            .flatten()
            .filter_map(|label| subject_of_label(label))
            .collect()
    }

    /// Problema de un conflicto entre piezas.
    fn conflict(&self, c: &crate::conflicts::Conflict) -> Problem {
        let effective = &self.ctx.effective;
        let managed: Vec<&String> = (c.subjects.iter())
            .filter(|s| *s == "main" || piece_info(effective, s).is_some())
            .collect();
        let corporate = !managed.is_empty() && managed.iter().all(|s| is_corporate(effective, s));
        let mut actions = vec![Resolution::Ask {
            intent: Intent::Resolve,
        }];
        actions.extend(managed.iter().map(|s| Resolution::Open {
            subject: (*s).clone(),
        }));
        let kind = serde_json::to_value(c.kind).unwrap_or_default();
        Problem {
            id: format!(
                "conflict:{}:{}",
                kind.as_str().unwrap_or_default(),
                c.subjects.join("+")
            ),
            kind: ProblemKind::Conflict,
            level: Level::Warning,
            subjects: c.subjects.clone(),
            provider: match c.providers.as_slice() {
                [one] => Some(*one),
                _ => None,
            },
            message: c.message.clone(),
            note: self
                .policy_note(corporate)
                .or_else(|| Some(c.hint.clone()).filter(|h| !h.is_empty())),
            request: None,
            corporate,
            actions: actions.into_iter().map(Action::from).collect(),
        }
    }

    /// Problema de una pieza que el cliente no ve. Descarta primero las causas conocidas, en el
    /// orden de la spec (4.7); solo sin ninguna se propone el diagnóstico con el agente.
    fn not_loaded(
        &self,
        provider: Provider,
        item: &verify::Item,
        plan: Option<&Plan>,
        known: &[Problem],
    ) -> Option<Problem> {
        let kind = match item.kind {
            verify::Kind::Skill => "skill",
            verify::Kind::Agent => "agent",
            verify::Kind::Mcp => "mcp",
        };
        let subject = format!("{kind}:{}", item.name);
        // El informe viene de la interfaz: solo cuenta lo que está declarado.
        let (origin, _) = piece_info(&self.ctx.effective, &subject)
            .filter(|(_, listed)| listed.is_empty() || listed.contains(&provider))?;
        let probe = Resolution::Probe { provider };
        let open = Resolution::Open {
            subject: subject.clone(),
        };
        let pending = plan.is_some_and(|p| {
            p.ops.iter().any(|op| {
                op.provider == provider
                    && matches!(op.op, OpKind::Create | OpKind::Update)
                    && subject_of_label(&op.label).as_ref() == Some(&subject)
            })
        });
        let related = |kinds: &[ProblemKind]| {
            known.iter().find(|p| {
                kinds.contains(&p.kind)
                    && p.subjects.contains(&subject)
                    && p.provider.is_none_or(|x| x == provider)
            })
        };
        let cause =
            related(&[ProblemKind::MissingEnv, ProblemKind::MissingCommand]).or_else(|| {
                related(&[
                    ProblemKind::Drift,
                    ProblemKind::Unmanaged,
                    ProblemKind::Invalid,
                    ProblemKind::Prerequisite,
                ])
            });
        let (note, actions): (String, Vec<Action>) = if pending {
            (
                pick(
                    "Tiene cambios sin aplicar.",
                    "It has changes not applied yet.",
                )
                .into(),
                vec![Resolution::Apply.into(), probe.into()],
            )
        } else if let Some(cause) = cause {
            let mut actions = cause.actions.clone();
            actions.push(probe.into());
            (cause.message.clone(), actions)
        } else if let Some(detail) = &item.detail {
            (
                format!("{} responde: {detail}", client_name(provider)),
                vec![open.into(), probe.into()],
            )
        } else {
            (
                pick("Un solo resultado negativo puede ser un fallo de la prueba: repítela antes de cambiar nada.", "A single negative result may be a failure of the test: repeat it before \
                 changing anything.").into(),
                vec![
                    Resolution::Ask { intent: Intent::Diagnose }.into(),
                    probe.into(),
                    open.into(),
                ],
            )
        };
        Some(Problem {
            id: format!("not_loaded:{}:{subject}", provider.id()),
            kind: ProblemKind::NotLoaded,
            level: Level::Warning,
            message: tr!(
                "{} no ve «{}».",
                "{} does not see “{}”.",
                client_name(provider),
                item.name
            ),
            note: Some(note),
            request: None,
            corporate: origin == Origin::Corporate,
            subjects: vec![subject],
            provider: Some(provider),
            actions,
        })
    }
}

/// Lo que va tras el primer punto (`env.API_KEY` → `API_KEY`).
fn name_after_dot(subject: &str) -> &str {
    subject.split_once('.').map_or(subject, |(_, name)| name)
}

/// Problema de no poder calcular el plan. Nunca se presenta como «sin cambios».
fn plan_problem(err: &Error) -> Problem {
    let mut actions = Vec::new();
    if let Error::Io { path, .. } | Error::Parse { path, .. } = err {
        actions.push(Resolution::Reveal { path: path.clone() });
    }
    actions.push(Resolution::CheckAgain);
    Problem {
        id: "operation:plan".into(),
        kind: ProblemKind::Operation,
        level: Level::Error,
        subjects: Vec::new(),
        provider: None,
        message: tr!("No se puede calcular qué cambiaría: {err}.", "Cannot work out what would change: {err}."),
        note: (actions.len() > 1).then(|| {
            pick("Reins no repara este archivo ni lo envía al asistente: puede contener credenciales.", "Reins does not repair this file or send it to the assistant: it may contain \
             credentials.")
                .into()
        }),
        request: None,
        corporate: false,
        actions: actions.into_iter().map(Action::from).collect(),
    }
}

/// Problemas de una configuración ya leída, con su plan (si se pudo calcular).
///
/// `target` es lo que se edita (un perfil o `@policy`) y `probes`, los últimos informes de
/// «Probar».
pub(crate) fn from_context(
    paths: &Paths,
    ctx: &Context,
    plan: &Result<Plan>,
    target: Option<&str>,
    probes: &[verify::Report],
) -> Vec<Problem> {
    let ops = plan.as_ref().map(|p| p.ops.as_slice()).unwrap_or_default();
    let foreign = (ops.iter()).any(|op| op.cause == Some(ConflictCause::Unmanaged));
    let composition = (ctx.layers.active_profile.as_deref())
        .and_then(|id| profile::load_text(paths, id).ok())
        .is_some_and(|text| compose::is_composition(&text));
    let builder = Builder {
        ctx,
        policy: target == Some(profile::POLICY_TARGET),
        composition,
        adoptable: if foreign {
            // Solo las piezas con nombre: sus identificadores son los de los nodos.
            (adopt::discover(paths, None)
                .map(|d| d.items)
                .unwrap_or_default())
            .into_iter()
            .map(|i| i.id)
            .collect()
        } else {
            Vec::new()
        },
    };
    let mut out: Vec<Problem> = ops.iter().filter_map(|op| builder.target(op)).collect();
    // El plan incluye los hallazgos de la validación y los de la traducción a cada cliente.
    let findings = plan.as_ref().map_or(&ctx.findings, |p| &p.findings);
    out.extend(findings.iter().filter_map(|f| builder.finding(f)));
    if let Err(err) = plan {
        out.push(plan_problem(err));
    }
    out.extend(ctx.conflicts.iter().map(|c| builder.conflict(c)));
    let not_loaded: Vec<Problem> = (probes.iter())
        .flat_map(|report| report.items.iter().map(|item| (report.provider, item)))
        .filter(|(_, item)| item.outcome == verify::Outcome::Missing)
        .filter_map(|(provider, item)| builder.not_loaded(provider, item, plan.as_ref().ok(), &out))
        .collect();
    out.extend(not_loaded);
    if ctx.library.quarantine > 0 {
        let count = ctx.library.quarantine;
        out.push(Problem {
            id: "quarantine".into(),
            kind: ProblemKind::Quarantine,
            level: Level::Warning,
            subjects: Vec::new(),
            provider: None,
            message: if count == 1 {
                pick(
                    "Una skill espera tu decisión en cuarentena.",
                    "One skill is waiting for your decision in quarantine.",
                )
                .into()
            } else {
                tr!(
                    "{count} skills esperan tu decisión en cuarentena.",
                    "{count} skills are waiting for your decision in quarantine."
                )
            },
            note: None,
            request: None,
            corporate: false,
            actions: vec![Resolution::ReviewLibrary { name: None }.into()],
        });
    }
    // Lo que impide aplicar, primero; `sort_by_key` conserva el orden de detección.
    out.sort_by_key(|p| (p.level != Level::Error, p.kind));
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|p| seen.insert(p.id.clone()));
    for problem in &mut out {
        problem.request = problem.actions.iter().find_map(|a| match a.run {
            Resolution::Ask { intent } => Some(request(intent, &problem.message)),
            _ => None,
        });
    }
    out
}

/// Petición con la que empieza la conversación sobre un problema.
fn request(intent: Intent, message: &str) -> String {
    match intent {
        Intent::Resolve => tr!(
            "Resuelve este problema con el cambio mínimo: {message}",
            "Resolve this problem with the smallest change: {message}"
        ),
        Intent::Diagnose => tr!(
            "Averigua por qué pasa esto y cómo arreglarlo: {message}",
            "Find out why this happens and how to fix it: {message}"
        ),
        Intent::Help => tr!(
            "Explícame qué cambió y ayúdame a decidir qué hacer: {message}",
            "Explain what changed and help me decide what to do: {message}"
        ),
    }
}

/// Cómo quedó un problema después de guardar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Ya no está.
    Resolved,
    /// Ya no está en la configuración, pero los clientes aún no tienen el cambio.
    NeedsApply,
    /// Solo una prueba nueva puede decirlo.
    NeedsProbe,
    /// Sigue ahí.
    Pending,
}

/// Resultado de volver a detectar un problema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Identificador del problema.
    pub id: String,
    /// Cómo quedó.
    pub outcome: Outcome,
    /// Motivo, si sigue pendiente.
    pub message: Option<String>,
    /// Acciones válidas ahora, si sigue pendiente.
    pub actions: Vec<Action>,
}

/// `text` con la primera letra en mayúscula: «subagente x» abre la frase.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Compara los problemas `ids`, vistos antes de guardar, con los de ahora.
pub(crate) fn check(ids: &[String], now: &[Problem], plan: Option<&Plan>) -> Vec<Check> {
    // Un error corregido a medias cambia de mensaje, y con él de huella: cuenta como pendiente.
    let stable = |id: &str| match id.split_once(':') {
        Some(("invalid" | "prerequisite", _)) => {
            id.rsplit_once(':').map_or(id, |(head, _)| head).to_string()
        }
        _ => id.to_string(),
    };
    let pending_changes = plan.is_some_and(|p| {
        (p.ops.iter()).any(|o| matches!(o.op, OpKind::Create | OpKind::Update | OpKind::Remove))
    });
    ids.iter()
        .map(|id| {
            let found = now.iter().find(|p| stable(&p.id) == stable(id));
            let outcome = match found {
                Some(_) => Outcome::Pending,
                None if pending_changes => Outcome::NeedsApply,
                None if id.starts_with("not_loaded:") => Outcome::NeedsProbe,
                // Sin plan no se sabe si los clientes están al día.
                None if plan.is_none() => Outcome::NeedsApply,
                None => Outcome::Resolved,
            };
            Check {
                id: id.clone(),
                outcome,
                message: found.map(|p| p.message.clone()),
                actions: found.map(|p| p.actions.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

/// Lo que hay en el disco frente a lo que escribe Reins, para decidir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comparison {
    /// Destino del plan.
    pub id: String,
    /// Descripción legible.
    pub label: String,
    /// Cliente.
    pub provider: Provider,
    /// Archivo.
    pub path: PathBuf,
    /// Lo que hay en el disco. De un archivo compartido, solo la entrada de Reins.
    pub current: String,
    /// Lo que escribiría Reins; ausente si ya no lo declara.
    pub reins: Option<String>,
    /// Huella de `current`: quien decide la devuelve para que solo se toque lo que se vio.
    pub sha256: String,
}

/// Registro con el que leer el destino de `op`: el de Reins o, si es ajeno, el que tomaría.
pub(crate) fn entry_of<'a>(op: &'a Op, ctx: &'a Context) -> Option<&'a Entry> {
    ctx.state.entries.get(&op.id).or(op.claim.as_ref())
}

/// Compara el destino `op` del plan con el disco, leyéndolo ahora.
///
/// # Errors
/// Se niega si el destino no se puede comparar (ya no existe o tiene otra forma).
pub(crate) fn compare(op: &Op, ctx: &Context) -> Result<Comparison> {
    let entry = entry_of(op, ctx).ok_or_else(|| {
        Error::Refused(tr!(
            "«{}» no se puede comparar desde Reins",
            "“{}” cannot be compared from Reins",
            op.label
        ))
    })?;
    let (value, parsed) = crate::apply::replaceable_value(entry)?;
    Ok(Comparison {
        id: op.id.clone(),
        label: op.label.clone(),
        provider: op.provider,
        path: op.path.clone(),
        sha256: sha256_hex(value.as_bytes()),
        current: readable(value, parsed.as_ref()),
        reins: op.preview.clone(),
    })
}

/// Valor de un destino en forma legible: las entradas de un archivo compartido, con sangría.
fn readable(value: String, parsed: Option<&Json>) -> String {
    parsed
        .and_then(|json| serde_json::to_string_pretty(json).ok())
        .unwrap_or(value)
}
