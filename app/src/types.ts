// Tipos que reflejan la serialización JSON del núcleo (`reins_core`).
// Si cambia una estructura en Rust, este archivo debe cambiar con ella.

export type Provider = "claude" | "codex";
export type Origin = "corporate" | "personal";
export type Level = "error" | "warning" | "info";
export type OpKind = "create" | "update" | "unchanged" | "remove" | "conflict";

export interface Sourced<T> {
  value: T;
  origin: Origin;
}

export interface ModelChoice {
  model: string | null;
  effort: string | null;
}

export interface Agent {
  name: string;
  description: string;
  instructions: string;
  /** Ausente cuando está vacío (el núcleo omite listas y mapas vacíos). */
  providers?: Provider[];
  models?: Partial<Record<Provider, ModelChoice>>;
  /** Archivo nativo por provider que se instala tal cual. */
  files?: Partial<Record<Provider, string>>;
  /** Campos nativos adicionales por provider. */
  extra?: Partial<Record<Provider, Record<string, unknown>>>;
  /** Conexiones propias (spec 19): skills precargadas, MCP y hooks suyos. */
  skills?: string[];
  mcp?: string[];
  hooks?: string[];
  /** En quién puede delegar; ausente, no se gestiona. */
  delegates?: string[] | null;
  contract?: Contract | null;
}

/** Qué recibe un subagente y qué devuelve (spec 19). */
export interface Contract {
  receives?: string[];
  returns?: { format?: string | null; statuses?: string[]; sections?: string[] };
}

export interface Mcp {
  name: string;
  type: "stdio" | "http";
  url: string | null;
  bearer_env: string | null;
  command: string | null;
  /** Ausentes cuando están vacíos. */
  args?: string[];
  env_vars?: string[];
  header_env?: Record<string, string>;
  env?: Record<string, string>;
  enabled?: boolean | null;
  providers?: Provider[];
  extra?: Partial<Record<Provider, Record<string, unknown>>>;
  /** Solo para los subagentes que lo listan. */
  exclusive?: boolean;
  codex_fallback?: "global" | "skip" | null;
}

export interface Hook {
  name: string;
  event: string;
  matcher: string | null;
  command: string;
  timeout: number | null;
  providers?: Provider[];
}

export interface EnvVar {
  name: string;
  description: string | null;
  required: boolean | null;
}

export interface Skill {
  name: string;
  path: string | null;
  providers?: Provider[];
}

export interface Override {
  subject: string;
  corporate: string;
  personal: string;
}

export interface Effective {
  providers: Sourced<Provider[]> | null;
  instructions: Sourced<string>[];
  orchestrator: [Provider, Sourced<ModelChoice>][];
  delegation_enabled: Sourced<boolean> | null;
  claude_to_codex: Sourced<boolean> | null;
  agents: Sourced<Agent>[];
  mcp: Sourced<Mcp>[];
  skills: Sourced<Skill>[];
  hooks: Sourced<Hook>[];
  env: Sourced<EnvVar>[];
  /** Archivos base de instrucciones: primero el corporativo, después el personal. */
  instructions_files: Sourced<string>[];
  /** Ajustes y reglas efectivos del asistente (ver docs/spec/18-reglas-asistente.md). */
  assistant: EffectiveAssistant;
  overrides: Override[];
}

// ---------------------------------------------------------------- asistente, conflictos y lienzo

export interface AssistantRule {
  name: string;
  text: string;
  enabled?: boolean | null;
}

/** Áreas que el asistente puede cambiar (docs/spec/18-reglas-asistente.md). */
export type AssistantPermission = "profile" | "skills" | "agent_files" | "instructions" | "hook_scripts" | "library" | "profiles" | "security" | "apply";
/** Garantías configurables del asistente. */
export type AssistantGuarantee = "confirm" | "hide_secrets" | "content_as_data" | "backup" | "preview";

export interface AssistantSettings {
  agent?: Provider | null;
  web?: boolean | null;
  check_security?: boolean | null;
  check_conflicts?: boolean | null;
  permissions?: Partial<Record<AssistantPermission, boolean>>;
  guarantees?: Partial<Record<AssistantGuarantee, boolean>>;
  rules?: AssistantRule[];
}

export interface EffectiveAssistant {
  agent: Sourced<Provider> | null;
  web: Sourced<boolean> | null;
  check_security: Sourced<boolean> | null;
  check_conflicts: Sourced<boolean> | null;
  permissions: Partial<Record<AssistantPermission, Sourced<boolean>>>;
  guarantees: Partial<Record<AssistantGuarantee, Sourced<boolean>>>;
  rules: Sourced<AssistantRule>[];
}

/** Dos hooks distintos en el mismo evento: información, no un conflicto. */
export interface HookCompanion {
  subjects: [string, string];
  provider: Provider;
  event: string;
  commands: string[];
}

export type ConflictKind = "overlap" | "hook-event" | "mcp-duplicate" | "delegation-target" | "name-clash";

export interface Conflict {
  kind: ConflictKind;
  /** Identificadores de nodo del lienzo: `skill:<n>`, `agent:<n>`, `hook:<n>`, `mcp:<n>`, `foreign-hook:<evento>`, `main`. */
  subjects: string[];
  providers: Provider[];
  message: string;
  hint: string;
  detail: string[];
}

export interface FileImpact {
  id: string;
  provider: Provider;
  label: string;
  path: string;
  op: OpKind;
  preview: string | null;
  before: string | null;
}

export interface SkillSecurity {
  name: string;
  state: string;
  findings: ScanFinding[];
  needs_decision: boolean;
}

export interface ProposalAnalysis {
  hypothetical: boolean;
  files: FileImpact[];
  resolved: Conflict[];
  introduced: Conflict[];
  remaining: Conflict[];
  security: SkillSecurity[];
  overridden: Override[];
  rules: Sourced<AssistantRule>[];
}

export interface CanvasPoint {
  x: number;
  y: number;
}

export interface CanvasLayout {
  version: number;
  nodes: Record<string, CanvasPoint>;
}

export interface Finding {
  level: Level;
  provider: Provider | null;
  subject: string;
  message: string;
}

export interface Detection {
  provider: Provider;
  binary: string | null;
  version: string | null;
  config_dir: string;
  config_dir_exists: boolean;
}

export interface InventoryItem {
  name: string;
  path: string;
  owner: "reins" | "external";
}

export interface Inventory {
  provider: Provider;
  model: string | null;
  delegation_enabled: boolean | null;
  agents: InventoryItem[];
  skills: InventoryItem[];
  mcp: InventoryItem[];
  hooks: string[];
  plugins: string[];
  managed_config: string | null;
  problems: string[];
}

export interface Paths {
  home: string;
  reins_home: string;
  claude_dir: string;
  claude_json: string;
  codex_dir: string;
  agents_skills_dir: string;
}

export interface Status {
  version: string;
  paths: Paths;
  detections: Detection[];
  inventories: Inventory[];
  providers: Provider[];
  active_profile: [string, string] | null;
  policy: string | null;
  security: EffectiveSecurity;
  library: { skills: number; quarantine: number };
  env: { store: string; missing: string[]; loaded_by_shell: boolean };
  effective: Effective;
  findings: Finding[];
  conflicts: Conflict[];
  /** Hooks distintos que comparten evento. Falta si el Reins del otro entorno es anterior. */
  hook_companions?: HookCompanion[];
}

export interface Op {
  id: string;
  provider: Provider;
  label: string;
  path: string;
  op: OpKind;
  reason: string | null;
  preview: string | null;
  /** Por qué Reins no puede tocarlo, si `op` es `conflict`. */
  cause?: "changed" | "removal_changed" | "unmanaged" | "other_manager" | null;
}

export interface Plan {
  providers: Provider[];
  effective: Effective;
  findings: Finding[];
  ops: Op[];
}

// ---------------------------------------------------------------- problemas (spec 24)

export type ProblemKind =
  | "operation"
  | "drift"
  | "unmanaged"
  | "invalid"
  | "prerequisite"
  | "conflict"
  | "not_loaded"
  | "missing_env"
  | "missing_command"
  | "quarantine";

/** Lo que se puede hacer con un problema. Lo decide el núcleo: aquí no se añade ninguna. */
export type ProblemAction = { label: string } & (
  | { do: "ask"; intent: "resolve" | "diagnose" | "help" }
  | { do: "open"; subject: string }
  | { do: "open_profile" | "import" | "open_catalog" | "choose_file" | "remove_reference" | "check_again" | "apply" }
  | { do: "compare" | "take_over" | "remove_anyway" | "forget" | "claim"; op: string }
  | { do: "keep_disk"; subject: string; provider: Provider }
  | { do: "adopt"; item: string }
  | { do: "exclude_client"; piece: PieceKind; name: string; providers: Provider[] }
  | { do: "remove_from_profile"; piece: PieceKind; name: string }
  | { do: "reveal"; path: string }
  | { do: "review_library"; name: string | null }
  | { do: "copy_command"; command: string }
  | { do: "open_docs"; url: string }
  | { do: "define_variable"; name: string }
  | { do: "probe"; provider: Provider }
);

export interface Problem {
  /** Estable mientras dure el problema. */
  id: string;
  kind: ProblemKind;
  /** `error` impide aplicar. */
  level: Level;
  /** Nodos del lienzo a los que afecta. */
  subjects: string[];
  provider: Provider | null;
  message: string;
  note: string | null;
  /** Petición que se deja escrita en el asistente; `null` si no ayuda. */
  request: string | null;
  /** Lo fija la política. */
  corporate: boolean;
  /** Solo las válidas ahora, la principal primero. */
  actions: ProblemAction[];
}

/** Cómo quedó un problema al volver a detectarlo. */
export interface ProblemCheck {
  id: string;
  outcome: "resolved" | "needs_apply" | "needs_probe" | "pending";
  message: string | null;
  actions: ProblemAction[];
}

/** Un destino en el cliente frente a lo que escribiría Reins. */
export interface Comparison {
  id: string;
  label: string;
  provider: Provider;
  path: string;
  current: string;
  /** `null` si Reins ya no lo declara. */
  reins: string | null;
  /** Huella de `current`: hay que devolverla al decidir. */
  sha256: string;
}

/** Contenido leído de un cliente que se enviaría al agente. */
export interface EvidenceSource {
  label: string;
  path: string;
  provider: Provider;
  /** Valores ocultados. */
  hidden: number;
  /** Por qué no se envía. */
  withheld: string | null;
}

export interface Evidence {
  text: string;
  sources: EvidenceSource[];
  subjects: string[];
}

/** Agente que revisa skills. */
export interface ReviewerChoice {
  agent: Provider | null;
  /** Lo fija la política. */
  locked: boolean;
  /** Revisor de la política que no está instalado: no se cambia por otro. */
  missing: Provider | null;
}

export interface ApplyReport {
  backup: string | null;
  applied: number;
  plan: Plan;
}

export interface RollbackReport {
  backup: string;
  restored: string[];
}

export interface LayerTexts {
  personal_path: string;
  personal: string | null;
  corporate_path: string;
  corporate: string | null;
}

// ---------------------------------------------------------------- 0.2: perfiles, biblioteca, agentes

export type SecurityLevel = "strict" | "standard" | "permissive";
export type Scope = "personal" | "corporate";
export type Severity = "block" | "review" | "info";
export type LineKind = "same" | "added" | "removed";

export interface Meta {
  name: string;
  description: string | null;
  version?: string | null;
}

export interface SecurityPolicy {
  level?: SecurityLevel | null;
  allow_scripts?: boolean | null;
  allow_network?: boolean | null;
  allowed_domains?: string[] | null;
  agent_review?: boolean | null;
  reviewer?: Provider | null;
}

export interface EffectiveSecurity {
  level: SecurityLevel;
  allow_scripts: boolean;
  allow_network: boolean;
  allowed_domains: string[];
  agent_review: boolean;
  reviewer: Provider | null;
  locked: string[];
}

/** Perfil o política tal como lo serializa el núcleo. Los campos vacíos pueden faltar. */
export interface Layer {
  schema: number;
  providers?: Provider[] | null;
  instructions?: string | null;
  meta?: Meta | null;
  orchestrator?: Partial<Record<Provider, ModelChoice>>;
  delegation?: { enabled?: boolean | null; claude_to_codex?: boolean | null };
  security?: SecurityPolicy;
  agents?: Agent[];
  mcp?: Mcp[];
  skills?: Skill[];
  hooks?: Hook[];
  env?: EnvVar[];
  instructions_file?: string | null;
  assistant?: AssistantSettings;
  privacy?: Privacy;
}

/** Envíos de los clientes que se apagan. Solo cuenta `true`. */
export interface Privacy {
  disable_telemetry?: boolean | null;
  disable_reports?: boolean | null;
  disable_nonessential_traffic?: boolean | null;
}

export interface ProfileSummary {
  id: string;
  name: string;
  description: string | null;
  active: boolean;
  agents: number;
  mcp: number;
  skills: number;
  problem: string | null;
}

export interface ProfileDetail {
  id: string;
  path: string;
  layer: Layer;
  text: string;
}

export interface PolicyDetail {
  path: string;
  layer: Layer | null;
  text: string | null;
}

export interface ScanFinding {
  rule: string;
  severity: Severity;
  file: string;
  line: number | null;
  excerpt: string;
  message: string;
  /** La persona ya aceptó este hallazgo con este mismo contenido. */
  accepted?: boolean;
}

/** Hallazgos de una regla en un archivo. */
export interface FindingGroup {
  rule: string;
  severity: Severity;
  file: string;
  message: string;
  accepted: boolean;
  lines: number[];
  count: number;
  /** Fragmentos distintos que lo causan: un dominio, un comando… */
  excerpts: string[];
}

export interface GithubOrigin {
  owner: string;
  repo: string;
  reference: string;
  commit?: string;
  path: string;
}

/** Procedencia de una skill; lo que no se sabe no aparece. */
export interface Provenance {
  license?: string;
  plugin?: string;
  origin?: GithubOrigin;
  upstream_sha256?: string;
}

export interface Risk {
  severity: string;
  file: string;
  description: string;
}

export interface AgentReview {
  agent: Provider;
  summary: string;
  telemetry: boolean;
  network: boolean;
  risks: Risk[];
  recommendation: "approve" | "review" | "reject";
}

export interface DiffLine {
  kind: LineKind;
  text: string;
}

export interface FileChange {
  path: string;
  before: string | null;
  after: string | null;
  diff: DiffLine[];
}

export interface CleanupProposal {
  agent: Provider;
  explanation: string;
  changes: FileChange[];
}

export interface LibrarySkill extends Provenance {
  name: string;
  description: string;
  scope: Scope;
  source: string;
  sha256: string;
  imported_at: number;
  modified: boolean;
}

export interface QuarantineItem extends Provenance {
  id: string;
  name: string;
  description: string;
  scope: Scope;
  source: string;
  sha256: string;
  findings: ScanFinding[];
  review: AgentReview | null;
  cleanup: CleanupProposal | null;
  attach_to: string | null;
  modified: boolean;
  created_at: number;
  /** Al aprobarla sustituye a la instalada con el mismo nombre. */
  replaces?: boolean;
}

/** Decisión recordada de aprobar una skill. */
export interface Approval {
  findings: { rule: string; file: string; sha256: string; severity: Severity }[];
  reason: string | null;
  approved_at: number;
}

export interface LibraryIndex {
  skills: Record<string, LibrarySkill>;
  quarantine: Record<string, QuarantineItem>;
  /** Por `ámbito/nombre`. */
  approvals?: Record<string, Approval>;
}

export type ImportSource =
  | { kind: "folder"; path: string }
  | { kind: "zip"; path: string }
  | { kind: "url"; url: string };

export interface ImportOptions {
  scope?: Scope | null;
  attach_to?: string | null;
  on_conflict?: "keep" | "replace";
  rename?: string | null;
  source_label?: string | null;
  /** Solo calcula el resultado, sin escribir nada. */
  dry_run?: boolean;
  /** Skills por nombre o carpeta; vacío, todas. */
  only?: string[];
  exclude?: string[];
  skills_only?: boolean;
  /** Huella del contenido visto en la vista previa: si el origen cambió, no se importa. */
  expected_sha256?: string | null;
}

/** Lo que ejecuta, recibe o puede hacer una pieza de un plugin. */
export interface PartDetail {
  kind: string;
  name: string;
  lines: string[];
}

export type ImportAction = "installed" | "quarantined" | "skipped";

/** Skill encontrada en el origen y lo que se hizo (o se haría) con ella. */
export interface ImportItem {
  name: string;
  description: string;
  path: string;
  action: ImportAction;
  reason: string | null;
  findings: FindingGroup[];
  license: string | null;
  plugin: string | null;
}

export type UpdateState = "current" | "outdated" | "unknown";
export type UpdateMode = "preview" | "apply" | "discard";

export interface UpdateStatus {
  name: string;
  scope: Scope;
  origin: GithubOrigin;
  latest: string | null;
  state: UpdateState;
  local_changes: boolean;
  detail: string | null;
}

export interface UpdateReport {
  name: string;
  from: string | null;
  to: string;
  action: ImportAction;
  applied: boolean;
  local_changes: boolean;
  changes: FileChange[];
  findings: FindingGroup[];
  notes: string[];
}

export interface ImportReport {
  dry_run: boolean;
  items: ImportItem[];
  details: PartDetail[];
  content_sha256: string;
  installed: string[];
  quarantined: string[];
  skipped: { name: string; reason: string }[];
  agents_added: string[];
  mcp_added: string[];
  notes: string[];
}

export interface ExportReport {
  file: string;
  skills: string[];
  warnings: string[];
}

export interface BundleImport {
  kind: "profile" | "policy";
  profile_id: string | null;
  skills: ImportReport;
  missing_env: string[];
  version: string | null;
  previous_version: string | null;
  archived: string | null;
}

/** Datos de un paquete leídos antes de importarlo. */
export interface BundleInfo {
  kind: "profile" | "policy";
  name: string | null;
  version: string | null;
  current_version: string | null;
  downgrade: boolean;
  skills: string[];
}

export type HistoryReason = "save" | "import" | "restore" | "snapshot";

/** Versión archivada de la política corporativa. */
export interface HistoryEntry {
  id: string;
  seq: number;
  version: string | null;
  name: string;
  created_at: number;
  reason: HistoryReason;
  source: string | null;
  skills: string[];
}

export interface VersionDiff {
  lines: DiffLine[];
  skills_added: string[];
  skills_removed: string[];
  skills_changed: string[];
}

export interface ProfileProposal {
  agent: Provider;
  text: string;
  diff: DiffLine[];
  problems: string[];
  /** Resumen legible de lo que cambia. */
  changes?: Change[];
}

export interface SecurityDetail {
  user: SecurityPolicy;
  effective: EffectiveSecurity;
}

// ---------------------------------------------------------------- variables y adopción

export interface EnvRequirement {
  name: string;
  pattern: boolean;
  description: string | null;
  required: boolean;
  origin: Origin | null;
  used_by: string[];
  in_store: boolean;
  in_environment: boolean;
}

export interface EnvStatus {
  store: string;
  store_exists: boolean;
  store_problem: string | null;
  loaded_by_shell: boolean;
  shell_snippet: string;
  requirements: EnvRequirement[];
  unused: string[];
  commands: CommandRequirement[];
}

/** Programa que usa la configuración; `path` ausente, no está instalado. */
export interface CommandRequirement {
  name: string;
  required: boolean;
  used_by: string[];
  path: string | null;
}

export type ItemKind = "mcp" | "agent" | "skill" | "hook" | "instructions" | "orchestrator" | "envfile";
export type Destination = "personal" | "corporate" | "ignore";

export interface DiscoveredItem {
  id: string;
  kind: ItemKind;
  name: string;
  providers: Provider[];
  summary: string;
  notes: string[];
  suggested: Destination;
  env: string[];
}

export interface Discovery {
  items: DiscoveredItem[];
  corporate_prefix: string | null;
}

export interface AdoptRequest {
  decisions: Record<string, Destination>;
  profile_id?: string | null;
  profile_name?: string | null;
  policy_name?: string | null;
  corporate_prefix?: string | null;
}

export interface AdoptReport {
  profile_id: string | null;
  policy_updated: boolean;
  personal: string[];
  corporate: string[];
  owned: number;
  notes: string[];
}

/** Identificador especial para editar la política corporativa en el editor. */
export const POLICY_ID = "@policy";

// ---------------------------------------------------------------- explorador y ayudas del editor

export interface BrowseEntry {
  path: string;
  dir: boolean;
  size: number;
  symlink: boolean;
}

export interface BrowseTree {
  root: string;
  single_file: boolean;
  entries: BrowseEntry[];
  truncated: boolean;
}

export interface FilePreview {
  path: string;
  size: number;
  /** `null` si el archivo es binario. */
  text: string | null;
  truncated: boolean;
  /** Campos del frontmatter si es un Markdown con cabecera. */
  front: { key: string; value: string }[] | null;
  /** Cuerpo del Markdown sin la cabecera. */
  body: string | null;
}

export interface AgentConversion {
  agent: Agent;
  notes: string[];
}

// ---------------------------------------------------------------- chat y prueba

export type ChatRole = "user" | "assistant";

export interface ChatTurn {
  role: ChatRole;
  text: string;
}

export type FileArea = "skill" | "agent" | "instructions" | "hook_script" | "mcp" | "hook";

/** Cambios que el asistente propone en un archivo fuera del perfil. */
export interface FileProposal {
  area: FileArea;
  /** Skill, `<subagente>/<provider>`, `policy`/`profile` o hook. */
  target: string;
  location: string;
  /** Si pertenece a la política (importar otra versión de la política lo sustituye). */
  corporate: boolean;
  changes: FileChange[];
  warnings: string[];
  problems: string[];
}

/** Acción de Reins propuesta por el asistente (la acción en sí solo la interpreta el núcleo). */
export interface ProposedAction {
  action: ({ do: string } & Record<string, unknown>) | null;
  summary: string;
  problems: string[];
}

export interface AssistantSaveReport {
  files: number;
  backup: string | null;
  policy_archived: boolean;
  done: string[];
  failed: string | null;
  apply_requested: boolean;
  /** Respaldo de la aplicación directa (sin vista previa), si se hizo con respaldo. */
  applied_backup: string | null;
}

/** Propuesta inválida que se devuelve al agente con sus errores; el núcleo la valida otra vez. */
export interface RejectedProposal {
  text: string | null;
  files: FileProposal[];
  actions: ProposedAction[];
}

export interface ChatReply {
  agent: Provider;
  reply: string;
  proposal: ProfileProposal | null;
  files: FileProposal[];
  actions: ProposedAction[];
  /** Si guardar exige confirmación; con la garantía desactivada la app guarda sola. */
  confirm: boolean;
  /** Análisis determinista del núcleo: archivos, conflictos y seguridad. */
  analysis: ProposalAnalysis | null;
  analysis_error: string | null;
  /** Archivos mencionados que no se enviaron porque no cabían enteros (nunca se recortan). */
  not_sent?: string[];
  /** La petición llevó contenido leído de los clientes: guardar exige confirmación. */
  foreign?: boolean;
  /** Permisos que impiden guardar lo propuesto. */
  denied?: { id: string; locked: boolean }[];
}

export type VerifyKind = "skill" | "agent" | "mcp";
export type VerifyOutcome = "verified" | "missing" | "foreign" | "manual";

export interface VerifyItem {
  kind: VerifyKind;
  name: string;
  outcome: VerifyOutcome;
  /** Motivo que da el cliente (por ejemplo, por qué no conecta un MCP). */
  detail?: string;
}

export interface VerifyReport {
  provider: Provider;
  items: VerifyItem[];
  seconds: number;
}

// ---------------------------------------------------------------- herencia, delegación e instrucciones

export interface Change {
  op: "added" | "removed" | "changed";
  text: string;
}

export interface Inherited {
  value: string | null;
  source: string;
}

export interface ClientDefaults {
  model: Inherited;
  effort: Inherited;
}

export interface NativeDefaults {
  claude: ClientDefaults;
  codex: ClientDefaults;
  codex_plugin: string | null;
}

export type DelegationTarget = { kind: "agent"; name: string } | { kind: "codex" } | { kind: "disabled" };

export interface DelegationReport {
  provider: Provider;
  target: DelegationTarget;
  ok: boolean;
  summary: string;
  tool_available: boolean | null;
  agents_listed: string[];
  delegated_to: string[];
  seconds: number;
  cost_usd: number | null;
}

export interface InstructionPart {
  origin: Origin;
  kind: "file" | "text";
  path: string | null;
  chars: number;
  missing: boolean;
}

export interface InstructionsPreview {
  provider: Provider;
  parts: InstructionPart[];
  destinations: string[];
  text: string;
}

// ---------------------------------------------------------------- adjuntos

export interface ImageInput {
  media_type: string;
  data: string;
}

export interface ChatAttachments {
  skills: string[];
  web: boolean;
  images: ImageInput[];
  /** Problemas a resolver: solo sus identificadores; la evidencia la reúne el núcleo. */
  problems?: string[];
  probes?: VerifyReport[];
  rejected?: RejectedProposal | null;
}

/** Perfil corporativo (spec 19). */
export interface CorporateSummary {
  id: string;
  name: string;
  version: string | null;
  active: boolean;
}

export interface PieceSummary {
  name: string;
  description: string;
}

export interface CatalogIndex {
  skills: PieceSummary[];
  agents: PieceSummary[];
  mcp: PieceSummary[];
  hooks: PieceSummary[];
  instructions: PieceSummary[];
}

export interface CatalogListing {
  personal: CatalogIndex;
  corporate: CatalogIndex | null;
}

export type PieceKind = "skill" | "agent" | "mcp" | "hook" | "instructions";

/** Pieza que ya está (o se parece a una que está) en la otra capa (spec 19, «Piezas en las dos capas»). */
export interface Overlap {
  other: "corporate" | "personal";
  name: string;
  sameness: "identical" | "different" | "similar";
  duplicated_in_clients: boolean;
  profiles: { id: string; name: string; active: boolean; dependents: string[] }[];
}

/** Esfuerzo de razonamiento que admite el núcleo. */
export type Effort = "low" | "medium" | "high" | "xhigh" | "max";

/** Cambio determinista de una composición. `set_providers` y `set_model` son de la vista de
 * pieza («En este perfil», docs/spec/20-vista-pieza.md, H4). */
export type CompositionEdit =
  | { op: "connect"; kind: PieceKind; name: string; to?: string | null; exclusive?: boolean; codex?: "global" | "skip" | null; corporate?: boolean }
  | { op: "disconnect"; kind: PieceKind; name: string; from?: string | null }
  | { op: "reorder"; list: "instructions" | "delegates"; agent?: string | null; names: string[] }
  /** Clientes de destino de la pieza en este perfil; `null`, todos. */
  | { op: "set_providers"; kind: PieceKind; name: string; providers: Provider[] | null }
  /** Modelo que sustituye el perfil para un subagente en un cliente; `null` quita la sustitución. */
  | { op: "set_model"; name: string; provider: Provider; model: string | null; effort: Effort | null };

// ---------------------------------------------------------------- vista de pieza (spec 20)

/** Formato de un archivo de pieza: decide cómo se leen sus campos y su cuerpo. */
export type FileFormat = "frontmatter" | "toml" | "markdown" | "script" | "text";

/** Un archivo de una pieza tal como lo lee el núcleo (`read_piece`). */
export interface PieceFile {
  /** `claude`, `codex`, `agent`, `skill`, `mcp`, `hook`, `script`, `instructions` o la ruta
   * relativa de un archivo extra de una skill. */
  id: string;
  label: string;
  path: string;
  format: FileFormat;
  /** En `toml`, la clave cuyo valor es el cuerpo (`developer_instructions`, `instructions`). */
  body_key: string | null;
  text: string;
  /** SHA-256 de `text`: huella para detectar «Cambió mientras editabas». */
  hash: string;
  editable: boolean;
  /** El cliente recibe este archivo tal cual (permite «Traer lo del disco a la pieza», D11). */
  literal: boolean;
  /** Un cliente ya usa este archivo directamente desde el catálogo: guardarlo surte efecto al momento. */
  live?: boolean;
}

/** Entrada de la pieza en la composición del destino. Para un subagente es su `AgentUse`; para
 * una skill, un MCP o un hook, dónde está conectada. Todos los campos son opcionales: la vista
 * solo lee los que entiende. */
export interface PieceUsage {
  from?: "own" | "corporate" | null;
  providers?: Provider[];
  skills?: (string | { name: string })[];
  mcp?: (string | { name: string })[];
  hooks?: (string | { name: string })[];
  delegates?: string[] | null;
  models?: Partial<Record<Provider, ModelChoice>>;
  /** Skill, MCP o hook: si está conectada al orquestador («Para todos»). */
  orchestrator?: boolean;
  /** Skill, MCP o hook: subagentes a los que está conectada. */
  agents?: string[];
  /** Bloque de instrucciones: posición en el orden de carga (desde 0). */
  position?: number;
}

/** Pieza leída del catálogo que le corresponde en el destino. */
export interface PieceDoc {
  kind: PieceKind;
  name: string;
  source: "own" | "corporate";
  editable: boolean;
  readonly_reason: string | null;
  /** El principal primero. */
  files: PieceFile[];
  usage: PieceUsage | null;
  /** Otros perfiles personales que usan la pieza. */
  used_by: string[];
  /** D2: si «Sustituirlo solo aquí» aplica en cada cliente. */
  model_override: { claude: boolean; codex: boolean };
  /** Pieza corporativa con otra personal del mismo nombre, que no se usa mientras la política la aporte. */
  personal_version?: boolean;
}

/** Campos de la cabecera de un archivo y su cuerpo. */
export interface FieldsReport {
  values: Record<string, string | number | boolean | string[]>;
  body: string;
  /** Cabecera ilegible: los campos pasan a solo lectura. */
  error: { line: number; message: string } | null;
}

/** Archivo que se escribe al guardar una pieza. */
export interface PieceWrite {
  id: string;
  text: string;
  expected_hash: string;
}

/** Resultado de guardar una pieza. */
export interface PieceSaveOutcome {
  saved: boolean;
  /** Archivos que cambiaron desde que se leyeron: no se escribió nada. */
  changed: string[];
  backup: string | null;
  policy_archived: boolean;
  /** Algún archivo guardado ya lo usaban los clientes: el cambio está activo sin aplicar. */
  live?: boolean;
  /** Pasos posteriores que fallaron tras guardar; lo guardado se queda. */
  warnings?: string[];
}

/** Comando de terminal `reins` incluido en la app (spec 22). */
export interface CliStatus {
  /** La app trae el binario `reins` junto a su ejecutable. */
  bundled: boolean;
  binary: string;
  installed: boolean;
  /** Enlace (`~/.local/bin/reins`) o carpeta añadida al PATH del usuario (Windows). */
  location: string;
  method: "link" | "user_path";
  on_path: boolean;
  /** Aviso: carpeta fuera del PATH, abrir una terminal nueva… */
  note: string | null;
  /** Hay un `reins` que no puso Reins: no se toca. */
  conflict: string | null;
}
