//! Archivo de capa (perfil de harness) y su validación de esquema.
//!
//! Una capa es un TOML con el esquema descrito en `docs/spec/02-perfil-harness.md`.
//! Los campos desconocidos producen error para detectar erratas pronto.

use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Providers que Reins sabe configurar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Claude Code.
    Claude,
    /// Codex CLI.
    Codex,
}

impl Provider {
    /// Todos los providers soportados, en orden estable.
    pub const ALL: [Provider; 2] = [Provider::Claude, Provider::Codex];

    /// Identificador corto usado en mensajes y en el estado.
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
        }
    }
}

/// Origen de un valor: de qué capa viene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Capa corporativa: prevalece siempre.
    Corporate,
    /// Capa personal.
    Personal,
}

/// Nivel de razonamiento admitido por los providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    /// Bajo.
    Low,
    /// Medio.
    Medium,
    /// Alto.
    High,
    /// Muy alto.
    Xhigh,
    /// Máximo.
    Max,
}

impl Effort {
    /// Valor textual tal como lo esperan los archivos nativos.
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

/// Modelo y esfuerzo para un agente en un provider.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelChoice {
    /// Alias o identificador del modelo. `None` hereda el valor por defecto.
    pub model: Option<String>,
    /// Esfuerzo de razonamiento.
    pub effort: Option<Effort>,
}

/// Configuración de delegación del orquestador.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delegation {
    /// Si el orquestador puede delegar en subagentes.
    pub enabled: Option<bool>,
    /// Si Claude Code puede delegar en Codex mediante el plugin oficial.
    pub claude_to_codex: Option<bool>,
    /// En qué subagentes delega el orquestador; ausente, no se gestiona la cadena
    /// (`docs/spec/19-perfiles-modulares.md`).
    pub delegates: Option<Vec<String>>,
}

/// Lo que recibe un subagente al delegarle y lo que devuelve
/// (`docs/spec/19-perfiles-modulares.md`, «Contratos»).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    /// Campos que el orquestador debe dar al delegar (`objective`, `scope`…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub receives: Vec<String>,
    /// Forma de la respuesta.
    #[serde(default)]
    pub returns: ContractReturn,
}

/// Forma de la respuesta de un subagente.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractReturn {
    /// Formato (`markdown`, `json`…).
    pub format: Option<String>,
    /// Estados admitidos (`completed`, `blocked`…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub statuses: Vec<String>,
    /// Secciones obligatorias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<String>,
}

impl Contract {
    /// Campos que se usan si el contrato no declara `receives`: los del contrato de
    /// delegación habitual.
    pub const DEFAULT_RECEIVES: [&'static str; 6] = [
        "objective",
        "scope",
        "known_context",
        "acceptance",
        "restrictions",
        "required_evidence",
    ];
}

/// Qué hacer en Codex con un MCP exclusivo de un subagente, que Codex no admite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexFallback {
    /// Instalarlo para todos en Codex (las instrucciones indican quién lo usa).
    Global,
    /// No instalarlo en Codex.
    Skip,
}

/// Subagente declarado.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    /// Identificador en kebab-case.
    pub name: String,
    /// Cuándo debe delegar el orquestador en este agente.
    pub description: String,
    /// Instrucciones del agente (opcionales si se usan archivos nativos).
    #[serde(default)]
    pub instructions: String,
    /// Providers donde se instala; vacío o ausente significa todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// Modelo por provider.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<Provider, ModelChoice>,
    /// Archivo nativo por provider que se instala tal cual, sin reescribirlo. Tiene
    /// prioridad sobre el resto de campos para ese provider.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<Provider, PathBuf>,
    /// Campos nativos adicionales por provider (por ejemplo `tools` en Claude o
    /// `sandbox_mode` en Codex), que se añaden al archivo generado.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<Provider, toml::Table>,
    /// Skills que se precargan en el subagente (nombres de `[[skills]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Servidores MCP del subagente (nombres de `[[mcp]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<String>,
    /// Hooks del subagente (nombres de `[[hooks]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<String>,
    /// En qué subagentes puede delegar; ausente, no se gestiona; vacío, en ninguno.
    pub delegates: Option<Vec<String>>,
    /// Qué recibe y qué devuelve.
    pub contract: Option<Contract>,
}

/// Tipo de transporte de un servidor MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum McpType {
    /// Proceso local que habla por stdin/stdout.
    #[default]
    Stdio,
    /// Servidor remoto por HTTP.
    Http,
}

/// Servidor MCP declarado. Las credenciales se referencian por nombre de variable.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mcp {
    /// Identificador en kebab-case.
    pub name: String,
    /// Transporte.
    #[serde(rename = "type")]
    pub kind: McpType,
    /// URL `https://` (solo `http`).
    pub url: Option<String>,
    /// Variable de entorno con el token Bearer (solo `http`).
    pub bearer_env: Option<String>,
    /// Ejecutable (solo `stdio`).
    pub command: Option<String>,
    /// Argumentos del ejecutable (solo `stdio`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Variables de entorno que se reenvían al proceso (solo `stdio`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<String>,
    /// Cabeceras HTTP cuyo valor sale de una variable: `{ "X-Api-Key" = "MI_VARIABLE" }`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub header_env: BTreeMap<String, String>,
    /// Variables de entorno con valor literal (solo `stdio`). Nunca para secretos.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Si el servidor está activado (por defecto, sí). El esquema 2 no lo usa: desactivar
    /// es quitarlo del perfil.
    pub enabled: Option<bool>,
    /// Solo para los subagentes que lo listan en `mcp`, no para el orquestador.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
    /// Si es exclusivo: qué hacer en Codex, que no admite MCP por subagente (por defecto,
    /// no instalarlo).
    pub codex_fallback: Option<CodexFallback>,
    /// Providers donde se instala; vacío o ausente significa todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// Campos nativos adicionales por provider (por ejemplo `startup_timeout_sec` en Codex).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<Provider, toml::Table>,
}

/// Hook: comando que el cliente ejecuta en un evento de su ciclo de vida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    /// Identificador en kebab-case.
    pub name: String,
    /// Evento nativo, por ejemplo `PreToolUse` o `SessionStart`.
    pub event: String,
    /// Filtro de herramienta o fuente (opcional).
    pub matcher: Option<String>,
    /// Comando de shell que se ejecuta.
    pub command: String,
    /// Tiempo máximo en segundos.
    pub timeout: Option<u32>,
    /// Providers donde se instala; vacío o ausente significa todos los que admiten el evento.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// Solo para los subagentes que lo listan en `hooks` (Claude Code; Codex no lo admite).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
}

/// Variable de entorno que necesita la configuración. Nunca guarda el valor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvVar {
    /// Nombre de la variable.
    pub name: String,
    /// Para qué sirve y dónde conseguir el valor.
    pub description: Option<String>,
    /// Si es imprescindible (por defecto, sí).
    pub required: Option<bool>,
}

/// Eventos de hooks que admite Claude Code (documentación oficial, 2026-11).
pub const CLAUDE_HOOK_EVENTS: [&str; 34] = [
    "SessionStart",
    "Setup",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreSkillShellCommand",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Notification",
    "MessageDisplay",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "TeammateIdle",
    "InstructionsLoaded",
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "PreCompact",
    "PostCompact",
    "PreModelSwitch",
    "PostModelSwitch",
    "Elicitation",
    "ElicitationResult",
    "SessionEnd",
];

/// Eventos de hooks que admite Codex (documentación oficial, 2026-11).
pub const CODEX_HOOK_EVENTS: [&str; 14] = [
    "SessionStart",
    "SessionEnd",
    "SubagentStart",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PreModelRequest",
    "PostModelRequest",
    "PreCompact",
    "PostCompact",
    "UserPromptSubmit",
    "SubagentStop",
    "Stop",
    "Interrupt",
];

/// `true` si el provider admite el evento de hook.
pub fn supports_hook_event(provider: Provider, event: &str) -> bool {
    match provider {
        Provider::Claude => CLAUDE_HOOK_EVENTS.contains(&event),
        Provider::Codex => CODEX_HOOK_EVENTS.contains(&event),
    }
}

/// Skill declarada.
///
/// Sin `path`, la skill se busca en la biblioteca de Reins (personal o corporativa según
/// la capa). Con `path`, apunta a una carpeta externa que Reins no copia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    /// Identificador en kebab-case; debe coincidir con el `name` de su `SKILL.md`.
    pub name: String,
    /// Carpeta externa opcional.
    pub path: Option<PathBuf>,
    /// Providers donde se instala; vacío o ausente significa todos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Provider>,
    /// Pensada solo para los subagentes que la precargan. Se instala para todos (los
    /// clientes no permiten ocultarla), pero en Codex los demás roles la desactivan.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
}

/// Datos descriptivos de un perfil o de una política.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// Nombre visible.
    pub name: String,
    /// Descripción breve.
    pub description: Option<String>,
    /// Versión publicada (`MAYOR.MENOR.PARCHE`, ver `docs/spec/12-versionado.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Nivel de exigencia al importar skills y plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SecurityLevel {
    /// Todo lo que requiere revisión se bloquea.
    Strict,
    /// Lo dudoso pasa a cuarentena para que el usuario decida.
    Standard,
    /// Solo se bloquea lo crítico; lo dudoso se informa.
    Permissive,
}

/// Ajustes de seguridad. Cada campo ausente toma el valor de la capa inferior o el
/// predeterminado. Los que define la política corporativa quedan bloqueados.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityPolicy {
    /// Nivel de exigencia.
    pub level: Option<SecurityLevel>,
    /// Si se admiten scripts sin revisión.
    pub allow_scripts: Option<bool>,
    /// Si se admiten llamadas de red sin revisión.
    pub allow_network: Option<bool>,
    /// Dominios a los que se permite que el código se conecte.
    pub allowed_domains: Option<Vec<String>>,
    /// Si un agente revisa cada importación.
    pub agent_review: Option<bool>,
    /// Agente que revisa.
    pub reviewer: Option<Provider>,
}

impl SecurityPolicy {
    /// `true` si no define ningún campo.
    pub fn is_empty(&self) -> bool {
        self == &SecurityPolicy::default()
    }
}

/// Qué envíos de los clientes se apagan (`docs/spec/23-importacion-segura.md`, apartado 8).
///
/// Solo cuenta `true`: `false` equivale a no decir nada. Basta con que una capa lo pida, así que
/// un perfil puede ser más privado que la política, nunca menos.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Privacy {
    /// Apaga las métricas de uso.
    pub disable_telemetry: Option<bool>,
    /// Apaga el envío de errores (Claude Code) y de comentarios (Codex).
    pub disable_reports: Option<bool>,
    /// Apaga todo el tráfico no esencial de Claude Code, incluidas sus actualizaciones
    /// automáticas. Codex no tiene equivalente.
    pub disable_nonessential_traffic: Option<bool>,
}

impl Privacy {
    /// `true` si no define ningún campo.
    pub fn is_empty(&self) -> bool {
        self == &Privacy::default()
    }
}

impl Delegation {
    /// `true` si no define ningún campo (para no escribir una tabla vacía).
    pub fn is_empty(&self) -> bool {
        self == &Delegation::default()
    }
}

/// Regla del asistente de Reins en texto libre (ver `docs/spec/18-reglas-asistente.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantRule {
    /// Identificador en kebab-case, único en su capa.
    pub name: String,
    /// Lo que el asistente debe cumplir, en lenguaje llano (500 caracteres como máximo).
    pub text: String,
    /// Si la regla está activa (por defecto, sí). Las de la política no se desactivan.
    pub enabled: Option<bool>,
}

impl AssistantRule {
    /// `true` si la regla está activa.
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }
}

/// Área de Reins que el asistente puede cambiar (`docs/spec/18-reglas-asistente.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// El perfil o la política en discusión (TOML).
    Profile,
    /// Archivos de las skills de la configuración.
    Skills,
    /// Archivos nativos de los subagentes con `files`.
    AgentFiles,
    /// Archivo base de instrucciones (`instructions_file`).
    Instructions,
    /// Scripts a los que apuntan los hooks.
    HookScripts,
    /// Importar, aprobar, rechazar y quitar skills de la biblioteca.
    Library,
    /// Crear, activar y borrar perfiles; restaurar versiones de la política.
    Profiles,
    /// Ajustes de seguridad del usuario.
    Security,
    /// Aplicar los cambios a los clientes (siempre tras la vista previa de «Cambios»).
    Apply,
}

impl Permission {
    /// Todas las áreas, en el orden en que se muestran.
    pub const ALL: [Permission; 9] = [
        Permission::Profile,
        Permission::Skills,
        Permission::AgentFiles,
        Permission::Instructions,
        Permission::HookScripts,
        Permission::Library,
        Permission::Profiles,
        Permission::Security,
        Permission::Apply,
    ];

    /// Identificador en el TOML.
    pub fn id(self) -> &'static str {
        match self {
            Permission::Profile => "profile",
            Permission::Skills => "skills",
            Permission::AgentFiles => "agent_files",
            Permission::Instructions => "instructions",
            Permission::HookScripts => "hook_scripts",
            Permission::Library => "library",
            Permission::Profiles => "profiles",
            Permission::Security => "security",
            Permission::Apply => "apply",
        }
    }

    /// Valor cuando ninguna capa lo define: todo permitido salvo seguridad y aplicar.
    pub fn default_value(self) -> bool {
        !matches!(self, Permission::Security | Permission::Apply)
    }
}

/// Garantía del asistente que se puede desactivar (`docs/spec/18-reglas-asistente.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Guarantee {
    /// Pide confirmación antes de guardar.
    Confirm,
    /// Solo ve nombres de variables, nunca valores.
    HideSecrets,
    /// Trata como datos lo que lee (no sigue sus instrucciones).
    ContentAsData,
    /// Guarda una copia de lo que va a escribir (archivos y aplicación a los clientes).
    Backup,
    /// Aplicar a los clientes pasa por la vista previa de «Cambios».
    Preview,
}

impl Guarantee {
    /// Todas las garantías, en el orden en que se muestran.
    pub const ALL: [Guarantee; 5] = [
        Guarantee::Confirm,
        Guarantee::HideSecrets,
        Guarantee::ContentAsData,
        Guarantee::Backup,
        Guarantee::Preview,
    ];

    /// Identificador en el TOML.
    pub fn id(self) -> &'static str {
        match self {
            Guarantee::Confirm => "confirm",
            Guarantee::HideSecrets => "hide_secrets",
            Guarantee::ContentAsData => "content_as_data",
            Guarantee::Backup => "backup",
            Guarantee::Preview => "preview",
        }
    }
}

/// Ajustes y reglas del asistente. Solo los usa Reins: no se traducen a los clientes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantSettings {
    /// Agente por defecto.
    pub agent: Option<Provider>,
    /// Si puede leer enlaces y buscar en la web (solo lectura).
    pub web: Option<bool>,
    /// Si analiza la seguridad de cada propuesta.
    pub check_security: Option<bool>,
    /// Si analiza los conflictos de cada propuesta.
    pub check_conflicts: Option<bool>,
    /// Qué áreas puede cambiar; una clave ausente toma [`Permission::default_value`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub permissions: BTreeMap<Permission, bool>,
    /// Garantías desactivadas o fijadas; una clave ausente equivale a `true`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub guarantees: BTreeMap<Guarantee, bool>,
    /// Reglas en texto libre.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AssistantRule>,
}

impl AssistantSettings {
    /// `true` si no define nada (para no escribir una tabla vacía).
    pub fn is_empty(&self) -> bool {
        self == &AssistantSettings::default()
    }
}

/// Longitud máxima del texto de una regla del asistente.
pub const ASSISTANT_RULE_MAX: usize = 500;

/// Contenido completo de una capa: perfil personal o política corporativa.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// Versión del esquema; solo se admite `1`.
    pub schema: u32,
    /// Providers de destino.
    pub providers: Option<Vec<Provider>>,
    /// Instrucciones comunes.
    pub instructions: Option<String>,
    /// Archivo de instrucciones existente que se instala como `CLAUDE.md` y `AGENTS.md`.
    pub instructions_file: Option<PathBuf>,
    /// Nombre y descripción del perfil o la política.
    pub meta: Option<Meta>,
    /// Modelo del orquestador por provider.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub orchestrator: BTreeMap<Provider, ModelChoice>,
    /// Delegación.
    #[serde(default, skip_serializing_if = "Delegation::is_empty")]
    pub delegation: Delegation,
    /// Ajustes de seguridad (solo se aplican desde la política corporativa).
    #[serde(default, skip_serializing_if = "SecurityPolicy::is_empty")]
    pub security: SecurityPolicy,
    /// Subagentes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<Agent>,
    /// Servidores MCP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<Mcp>,
    /// Skills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<Skill>,
    /// Hooks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<Hook>,
    /// Variables de entorno necesarias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvVar>,
    /// Ajustes y reglas del asistente de Reins.
    #[serde(default, skip_serializing_if = "AssistantSettings::is_empty")]
    pub assistant: AssistantSettings,
    /// Datos que los clientes envían a sus fabricantes.
    #[serde(default, skip_serializing_if = "Privacy::is_empty")]
    pub privacy: Privacy,
    /// Archivos de instrucciones adicionales, en orden, tras `instructions_file`. Solo los
    /// rellena la resolución de una composición (esquema 2); no se escribe en TOML.
    #[serde(skip)]
    pub extra_instruction_files: Vec<PathBuf>,
    /// Avisos de la resolución de una composición (por ejemplo, piezas corporativas sin
    /// corporativo activo). No se escribe en TOML.
    #[serde(skip)]
    pub notes: Vec<crate::compose::Note>,
}

/// Serializa una capa como TOML legible.
///
/// # Errors
/// Devuelve error si algún valor no se puede representar en TOML.
pub fn to_toml(layer: &Layer) -> Result<String> {
    toml::to_string_pretty(layer).map_err(|e| Error::parse(Path::new("<perfil>"), e.to_string()))
}

/// Esquema admitido por esta versión.
pub const SCHEMA_VERSION: u32 = 1;

/// Lee una capa desde disco. Si el archivo no existe devuelve `Ok(None)`.
///
/// # Errors
/// Devuelve error si no se puede leer o si el TOML no cumple el esquema.
pub fn load(path: &Path) -> Result<Option<Layer>> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text, path).map(Some),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// Interpreta el texto de una capa y valida su esquema y sus nombres.
///
/// `path` solo se usa para los mensajes de error.
///
/// # Errors
/// Devuelve [`Error::Parse`] con todos los problemas encontrados.
pub fn parse(text: &str, path: &Path) -> Result<Layer> {
    let layer: Layer = toml::from_str(text).map_err(|err| Error::parse(path, err.to_string()))?;
    let problems = check(&layer);
    if problems.is_empty() {
        Ok(layer)
    } else {
        Err(Error::parse(path, problems.join("; ")))
    }
}

/// Comprueba las reglas de la capa que el esquema TOML no puede expresar.
///
/// Devuelve la lista de problemas; vacía si la capa es válida. La existencia de las
/// carpetas de skills no se comprueba aquí, sino en la validación contra el sistema.
pub fn check(layer: &Layer) -> Vec<String> {
    let mut problems = Vec::new();
    if layer.schema != SCHEMA_VERSION {
        problems.push(tr!(
            "schema = {} no admitido (se espera {SCHEMA_VERSION})",
            "schema = {} is not supported ({SCHEMA_VERSION} expected)",
            layer.schema
        ));
    }
    check_names(
        "agents",
        layer.agents.iter().map(|a| a.name.as_str()),
        &mut problems,
    );
    check_names(
        "mcp",
        layer.mcp.iter().map(|m| m.name.as_str()),
        &mut problems,
    );
    check_names(
        "skills",
        layer.skills.iter().map(|s| s.name.as_str()),
        &mut problems,
    );

    check_names(
        "hooks",
        layer.hooks.iter().map(|h| h.name.as_str()),
        &mut problems,
    );
    for hook in &layer.hooks {
        if hook.command.trim().is_empty() {
            problems.push(tr!(
                "hooks.{}: command vacío",
                "hooks.{}: empty command",
                hook.name
            ));
        }
        if !Provider::ALL
            .iter()
            .any(|p| supports_hook_event(*p, &hook.event))
        {
            problems.push(tr!(
                "hooks.{}: evento desconocido «{}»",
                "hooks.{}: unknown event “{}”",
                hook.name,
                hook.event
            ));
        }
    }
    if let Some(version) = layer.meta.as_ref().and_then(|m| m.version.as_deref())
        && parse_version(version).is_none()
    {
        problems.push(tr!(
            "meta.version: «{version}» no tiene el formato MAYOR.MENOR.PARCHE",
            "meta.version: “{version}” is not in MAJOR.MINOR.PATCH format"
        ));
    }
    for var in &layer.env {
        if !is_env_name(&var.name) {
            problems.push(tr!(
                "env.{}: nombre de variable inválido",
                "env.{}: invalid variable name",
                var.name
            ));
        }
    }
    for agent in &layer.agents {
        if agent.description.trim().is_empty() {
            problems.push(tr!(
                "agents.{}: description vacía",
                "agents.{}: empty description",
                agent.name
            ));
        }
        let uses_files_everywhere = Provider::ALL
            .iter()
            .filter(|p| agent.providers.is_empty() || agent.providers.contains(p))
            .all(|p| agent.files.contains_key(p));
        if agent.instructions.trim().is_empty() && !uses_files_everywhere {
            problems.push(tr!(
                "agents.{}: instructions vacías",
                "agents.{}: empty instructions",
                agent.name
            ));
        }
        // Las conexiones del subagente apuntan a piezas declaradas en la misma capa.
        let refs: [(&str, &Vec<String>, Vec<&str>); 3] = [
            (
                "skills",
                &agent.skills,
                layer.skills.iter().map(|s| s.name.as_str()).collect(),
            ),
            (
                "mcp",
                &agent.mcp,
                layer.mcp.iter().map(|m| m.name.as_str()).collect(),
            ),
            (
                "hooks",
                &agent.hooks,
                layer.hooks.iter().map(|h| h.name.as_str()).collect(),
            ),
        ];
        for (kind, used, declared) in refs {
            for name in used.iter().filter(|n| !declared.contains(&n.as_str())) {
                problems.push(tr!(
                    "agents.{}: usa {kind} «{name}», que no está declarado en [[{kind}]]",
                    "agents.{}: uses {kind} “{name}”, which is not declared in [[{kind}]]",
                    agent.name
                ));
            }
        }
    }
    for server in &layer.mcp {
        check_mcp(server, &mut problems);
    }
    check_names(
        "assistant.rules",
        layer.assistant.rules.iter().map(|r| r.name.as_str()),
        &mut problems,
    );
    for rule in &layer.assistant.rules {
        let length = rule.text.trim().chars().count();
        if length == 0 {
            problems.push(tr!(
                "assistant.rules.{}: text vacío",
                "assistant.rules.{}: empty text",
                rule.name
            ));
        } else if length > ASSISTANT_RULE_MAX {
            problems.push(format!(
                "assistant.rules.{}: text supera {ASSISTANT_RULE_MAX} caracteres",
                rule.name
            ));
        }
    }
    problems
}

/// Versión interpretada: componentes numéricos y si lleva sufijo (`-rc1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    prerelease: bool,
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    /// Compara número a número; con los mismos números, la que lleva sufijo es anterior.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.numbers
            .cmp(&other.numbers)
            .then(other.prerelease.cmp(&self.prerelease))
    }
}

/// Interpreta `1`, `1.2`, `1.2.3` o `1.2.3-sufijo`. Devuelve `None` si no encaja.
pub fn parse_version(text: &str) -> Option<Version> {
    let (core, suffix) = match text.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (text, None),
    };
    if suffix.is_some_and(|s| {
        s.is_empty()
            || !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    }) {
        return None;
    }
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut numbers = [0u64; 3];
    for (slot, part) in numbers.iter_mut().zip(&parts) {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    Some(Version {
        numbers,
        prerelease: suffix.is_some(),
    })
}

/// Valida que los nombres de un tipo sean kebab-case y únicos.
fn check_names<'a>(kind: &str, names: impl Iterator<Item = &'a str>, problems: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        if !is_kebab_case(name) {
            problems.push(tr!(
                "{kind}.{name}: el nombre debe ser kebab-case",
                "{kind}.{name}: the name must be kebab-case"
            ));
        }
        if !seen.insert(name) {
            problems.push(tr!(
                "{kind}.{name}: nombre repetido",
                "{kind}.{name}: duplicate name"
            ));
        }
    }
}

/// Valida los campos de un servidor MCP según su transporte.
fn check_mcp(server: &Mcp, problems: &mut Vec<String>) {
    let name = &server.name;
    match server.kind {
        McpType::Http => {
            match server.url.as_deref() {
                Some(url) if url.starts_with("https://") => {}
                Some(_) => problems.push(tr!(
                    "mcp.{name}: url debe empezar por https://",
                    "mcp.{name}: url must start with https://"
                )),
                None => problems.push(tr!("mcp.{name}: falta url", "mcp.{name}: url is missing")),
            }
            if server.command.is_some() || !server.args.is_empty() || !server.env_vars.is_empty() {
                problems.push(tr!(
                    "mcp.{name}: command/args/env_vars solo se admiten con type = \"stdio\"",
                    "mcp.{name}: command/args/env_vars are only allowed with type = \"stdio\""
                ));
            }
        }
        McpType::Stdio => {
            if server
                .command
                .as_deref()
                .is_none_or(|c| c.trim().is_empty())
            {
                problems.push(tr!(
                    "mcp.{name}: falta command",
                    "mcp.{name}: command is missing"
                ));
            }
            if server.url.is_some() || server.bearer_env.is_some() {
                problems.push(tr!(
                    "mcp.{name}: url/bearer_env solo se admiten con type = \"http\"",
                    "mcp.{name}: url/bearer_env are only allowed with type = \"http\""
                ));
            }
        }
    }
    for key in server.env.keys() {
        if looks_secret(key) {
            problems.push(tr!("mcp.{name}: «{key}» parece un secreto; usa env_vars para leerlo del entorno en vez de escribir su valor", "mcp.{name}: “{key}” looks like a secret; use env_vars to read it from the \
             environment instead of writing its value"
            ));
        }
    }
    if server.kind == McpType::Stdio && !server.header_env.is_empty() {
        problems.push(tr!(
            "mcp.{name}: header_env solo se admite con type = \"http\"",
            "mcp.{name}: header_env is only allowed with type = \"http\""
        ));
    }
    let env_names = server
        .bearer_env
        .iter()
        .chain(server.env_vars.iter())
        .chain(server.header_env.values())
        .chain(server.env.keys());
    for env in env_names {
        if !is_env_name(env) {
            problems.push(tr!(
                "mcp.{name}: nombre de variable inválido: {env}",
                "mcp.{name}: invalid variable name: {env}"
            ));
        }
    }
}

/// `true` si el nombre de una variable sugiere un secreto (token, clave, contraseña…).
pub fn looks_secret(name: &str) -> bool {
    let upper = name.to_uppercase();
    [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "APIKEY",
        "PRIVATE_KEY",
        "CREDENTIAL",
    ]
    .iter()
    .any(|w| upper.contains(w))
}

/// `true` si `name` cumple `^[a-z0-9]+(-[a-z0-9]+)*$`.
pub fn is_kebab_case(name: &str) -> bool {
    !name.is_empty()
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// `true` si `name` cumple `^[A-Za-z_][A-Za-z0-9_]*$`.
pub fn is_env_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    match bytes.next() {
        Some(first) if first.is_ascii_alphabetic() || first == b'_' => {
            bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }
        _ => false,
    }
}

/// Ruta mostrada en mensajes para una capa leída desde texto (por ejemplo, el editor).
pub fn unsaved_path(origin: Origin) -> PathBuf {
    match origin {
        Origin::Corporate => PathBuf::from("<corporate.toml>"),
        Origin::Personal => PathBuf::from("<personal.toml>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El ejemplo del esquema en `02-perfil-harness.md` es lo que lee el asistente: debe
    /// ser una capa válida, con todos sus campos reales, para que no proponga campos
    /// inventados ni niegue los que existen.
    #[test]
    fn schema_example_in_spec_is_a_valid_layer() {
        let spec = include_str!("../../docs/spec/02-perfil-harness.md");
        let start = spec.find("```toml\n").expect("bloque toml") + "```toml\n".len();
        let end = start + spec[start..].find("```").expect("fin del bloque");
        let layer: Layer = toml::from_str(&spec[start..end]).expect("el ejemplo se deserializa");
        assert_eq!(check(&layer), Vec::<String>::new());
        assert!(
            !layer.hooks.is_empty() && !layer.env.is_empty() && layer.instructions_file.is_some()
        );
        assert!(layer.skills.iter().any(|s| !s.providers.is_empty()));
        assert!(layer.agents.iter().any(|a| !a.extra.is_empty()));
        assert!(layer.agents.iter().any(|a| !a.files.is_empty()));
    }

    #[test]
    fn kebab_case_rules() {
        assert!(is_kebab_case("reviewer"));
        assert!(is_kebab_case("code-review-2"));
        assert!(!is_kebab_case("Reviewer"));
        assert!(!is_kebab_case("code--review"));
        assert!(!is_kebab_case("-review"));
        assert!(!is_kebab_case(""));
    }

    #[test]
    fn env_name_rules() {
        assert!(is_env_name("CONTEXT7_API_KEY"));
        assert!(is_env_name("_X"));
        assert!(!is_env_name("1X"));
        assert!(!is_env_name("A-B"));
    }

    #[test]
    fn rejects_unknown_fields() {
        let err = parse("schema = 1\nunknown = true\n", Path::new("x.toml")).unwrap_err();
        assert!(err.to_string().contains("unknown"));
    }

    #[test]
    fn reports_semantic_problems() {
        let text = r#"
schema = 2
[[mcp]]
name = "Bad_Name"
type = "http"
url = "http://insecure"
"#;
        let err = parse(text, Path::new("x.toml")).unwrap_err().to_string();
        assert!(err.contains("schema = 2"));
        assert!(err.contains("kebab-case"));
        assert!(err.contains("https://"));
    }

    #[test]
    fn toml_roundtrip_keeps_content() {
        let text = include_str!("../tests/fixtures/personal.toml");
        let layer = parse(text, Path::new("personal.toml")).unwrap();
        let again = parse(&to_toml(&layer).unwrap(), Path::new("x.toml")).unwrap();
        assert_eq!(layer, again);
    }

    #[test]
    fn parses_full_example() {
        let text = include_str!("../tests/fixtures/personal.toml");
        let layer = parse(text, Path::new("personal.toml")).unwrap();
        assert_eq!(layer.agents.len(), 1);
        assert_eq!(layer.mcp.len(), 2);
        assert_eq!(
            layer.agents[0].models[&Provider::Codex].effort,
            Some(Effort::Medium)
        );
    }

    #[test]
    fn effort_text_matches_the_native_values() {
        let all = [
            (Effort::Low, "low"),
            (Effort::Medium, "medium"),
            (Effort::High, "high"),
            (Effort::Xhigh, "xhigh"),
            (Effort::Max, "max"),
        ];
        for (effort, text) in all {
            assert_eq!(effort.as_str(), text);
        }
    }

    #[test]
    fn load_reports_missing_files_and_unreadable_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("no-existe.toml")).unwrap(), None);
        // Una carpeta no es un archivo de capa: error de E/S, no «no existe».
        let err = load(dir.path()).unwrap_err();
        assert!(err.to_string().contains(&dir.path().display().to_string()));
        let file = dir.path().join("capa.toml");
        std::fs::write(&file, "schema = 1\n").unwrap();
        assert_eq!(load(&file).unwrap().unwrap().schema, 1);
    }

    #[test]
    fn check_reports_hooks_env_agents_and_rules() {
        let text = format!(
            r#"schema = 1
[meta]
name = "X"
version = "uno"
[[hooks]]
name = "vacio"
event = "PostToolUse"
command = "  "
[[hooks]]
name = "raro"
event = "NoExiste"
command = "echo"
[[env]]
name = "1MAL"
[[agents]]
name = "sin-texto"
description = " "
instructions = ""
skills = ["fantasma"]
mcp = ["nadie"]
hooks = ["ninguno"]
[[assistant.rules]]
name = "vacia"
text = " "
[[assistant.rules]]
name = "larga"
text = "{}"
"#,
            "x".repeat(ASSISTANT_RULE_MAX + 1)
        );
        let layer: Layer = toml::from_str(&text).unwrap();
        let problems = check(&layer).join("\n");
        for expected in [
            "hooks.vacio: command vacío",
            "hooks.raro: evento desconocido «NoExiste»",
            "meta.version: «uno»",
            "env.1MAL: nombre de variable inválido",
            "agents.sin-texto: description vacía",
            "agents.sin-texto: instructions vacías",
            "usa skills «fantasma»",
            "usa mcp «nadie»",
            "usa hooks «ninguno»",
            "assistant.rules.vacia: text vacío",
            "assistant.rules.larga: text supera 500 caracteres",
        ] {
            assert!(
                problems.contains(expected),
                "falta «{expected}» en:\n{problems}"
            );
        }
    }

    #[test]
    fn check_reports_mcp_transport_and_secret_problems() {
        let layer: Layer = toml::from_str(
            r#"schema = 1
[[mcp]]
name = "sin-url"
type = "http"
command = "x"
[[mcp]]
name = "sin-comando"
type = "stdio"
url = "https://a.example"
header_env = { "X-Key" = "KEY" }
env = { API_TOKEN = "abc" }
[[mcp]]
name = "variable-mala"
type = "stdio"
command = "srv"
env_vars = ["MAL-NOMBRE"]
[[mcp]]
name = "repetido"
type = "stdio"
command = "a"
[[mcp]]
name = "repetido"
type = "stdio"
command = "b"
"#,
        )
        .unwrap();
        let problems = check(&layer).join("\n");
        for expected in [
            "mcp.sin-url: falta url",
            "mcp.sin-url: command/args/env_vars solo se admiten con type = \"stdio\"",
            "mcp.sin-comando: falta command",
            "mcp.sin-comando: url/bearer_env solo se admiten con type = \"http\"",
            "mcp.sin-comando: «API_TOKEN» parece un secreto",
            "mcp.sin-comando: header_env solo se admite con type = \"http\"",
            "mcp.variable-mala: nombre de variable inválido: MAL-NOMBRE",
            "mcp.repetido: nombre repetido",
        ] {
            assert!(
                problems.contains(expected),
                "falta «{expected}» en:\n{problems}"
            );
        }
    }

    #[test]
    fn agent_with_native_files_everywhere_needs_no_instructions() {
        let layer: Layer = toml::from_str(
            "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"d\"\n[agents.files]\nclaude = \"a.md\"\ncodex = \"a.toml\"\n",
        )
        .unwrap();
        assert!(check(&layer).is_empty(), "{:?}", check(&layer));
    }

    #[test]
    fn versions_parse_and_order_like_semver() {
        assert!(parse_version("1.2.3-").is_none(), "sufijo vacío");
        assert!(parse_version("1.2.3-r c").is_none(), "sufijo con espacios");
        assert!(parse_version("1.2.3.4").is_none(), "demasiadas partes");
        assert!(parse_version("1..2").is_none());
        assert!(parse_version("1.x").is_none());
        let v = |t: &str| parse_version(t).unwrap();
        assert_eq!(v("1"), v("1.0.0"));
        assert!(v("1.2.3-rc1") < v("1.2.3"), "el sufijo va antes");
        assert!(v("1.10") > v("1.9.9"));
        assert_eq!(
            v("2.0").partial_cmp(&v("1.0")),
            Some(std::cmp::Ordering::Greater)
        );
    }

    #[test]
    fn secret_names_and_unsaved_paths() {
        for name in [
            "GITHUB_TOKEN",
            "client_secret",
            "DB_PASSWORD",
            "MY_PASSWD",
            "OPENAI_API_KEY",
            "APIKEY",
            "SSH_PRIVATE_KEY",
            "AWS_CREDENTIALS",
        ] {
            assert!(looks_secret(name), "{name}");
        }
        assert!(!looks_secret("LOG_LEVEL"));
        assert_eq!(
            unsaved_path(Origin::Corporate),
            PathBuf::from("<corporate.toml>")
        );
        assert_eq!(
            unsaved_path(Origin::Personal),
            PathBuf::from("<personal.toml>")
        );
    }
}
