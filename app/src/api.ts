// Llamadas a los comandos Tauri definidos en `src-tauri/src/main.rs`.
// Cada función devuelve una promesa que se rechaza con el mensaje de error del núcleo.
//
// Cada llamada va al entorno actual (`env.ts`, docs/spec/21-windows-y-wsl.md): en `local`,
// al comando de Tauri del mismo nombre; en una distribución de WSL, a `env_call`, que la
// ejecuta allí con el mismo nombre y los mismos argumentos.

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { currentEnv } from "./env";
import type { Lang } from "./i18n";
import type { LanguageChoice } from "./window";
import type {
  AdoptReport,
  AdoptRequest,
  Agent,
  AgentConversion,
  AgentReview,
  ApplyReport,
  BrowseTree,
  ChatReply,
  ChatAttachments,
  ChatTurn,
  CanvasLayout,
  ProposalAnalysis,
  DelegationReport,
  DelegationTarget,
  ImageInput,
  InstructionsPreview,
  NativeDefaults,
  BundleImport,
  BundleInfo,
  CliStatus,
  CleanupProposal,
  AssistantSaveReport,
  CatalogListing,
  CompositionEdit,
  FieldsReport,
  FileFormat,
  Overlap,
  PieceDoc,
  PieceSaveOutcome,
  PieceWrite,
  PieceKind,
  CorporateSummary,
  FileProposal,
  ProposedAction,
  Discovery,
  EnvStatus,
  ExportReport,
  FilePreview,
  HistoryEntry,
  ImportOptions,
  ImportReport,
  ImportSource,
  Scope,
  UpdateMode,
  UpdateReport,
  UpdateStatus,
  Layer,
  LibraryIndex,
  Mcp,
  Plan,
  PolicyDetail,
  ProfileDetail,
  ProfileProposal,
  ProfileSummary,
  Provider,
  QuarantineItem,
  RollbackReport,
  SecurityDetail,
  SecurityPolicy,
  Status,
  VerifyReport,
  VersionDiff,
  Problem,
  ProblemCheck,
  Comparison,
  Evidence,
  ReviewerChoice,
} from "./types";

/** Comandos que solo existen en la ventana. */
const WINDOW_ONLY = new Set(["image_from_path", "open_docs"]);
/** Comandos de la ventana que aceptan el entorno (`env`) para traducir sus rutas. */
const WINDOW_WITH_ENV = new Set(["reveal_path", "open_terminal"]);

/** Enruta `command` al entorno actual. `image_from_path` lee siempre en la ventana: la imagen
 * llega al entorno como contenido. */
const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
  const env = currentEnv();
  if (env === "local" || WINDOW_ONLY.has(command)) return tauriInvoke<T>(command, args);
  if (command === "cancel_agent") return tauriInvoke<T>("env_cancel", { env });
  if (WINDOW_WITH_ENV.has(command)) return tauriInvoke<T>(command, { ...args, env });
  return tauriInvoke<T>("env_call", { env, command, args: args ?? {} });
};

export const api = {
  status: () => invoke<Status>("get_status"),
  plan: () => invoke<Plan>("get_plan"),
  apply: () => invoke<ApplyReport>("apply_plan"),
  rollback: () => invoke<RollbackReport>("rollback_last"),

  // Problemas y su solución (docs/spec/24-resolucion-de-problemas.md). Las decisiones sobre un
  // destino llevan la huella de lo que se comparó.
  problems: (target: string | null, probes: VerifyReport[]) => invoke<Problem[]>("get_problems", { target, probes }),
  checkProblems: (target: string | null, ids: string[]) => invoke<ProblemCheck[]>("check_problems", { target, ids }),
  compareTarget: (id: string) => invoke<Comparison>("compare_target", { id }),
  takeOver: (id: string, expectedSha256: string) => invoke<void>("take_over_drift", { id, expectedSha256 }),
  claimUnmanaged: (id: string, expectedSha256: string) => invoke<void>("claim_unmanaged", { id, expectedSha256 }),
  forgetManaged: (id: string) => invoke<void>("forget_managed", { id }),
  setInstructionsFile: (id: string, file: string | null) => invoke<void>("set_instructions_file", { id, file }),
  openDocs: (url: string) => invoke<void>("open_docs", { url }),

  listProfiles: () => invoke<ProfileSummary[]>("list_profiles"),
  getProfile: (id: string) => invoke<ProfileDetail>("get_profile", { id }),
  saveProfile: (id: string, layer: Layer) => invoke<void>("save_profile", { id, layer }),
  saveProfileText: (id: string, text: string) => invoke<void>("save_profile_text", { id, text }),
  listCorporates: () => invoke<CorporateSummary[]>("list_corporates"),
  activateCorporate: (id: string | null) => invoke<void>("activate_corporate", { id }),
  createCorporate: (name: string) => invoke<string>("create_corporate", { name }),
  deleteCorporate: (id: string) => invoke<void>("delete_corporate", { id }),
  catalogIndex: () => invoke<CatalogListing>("catalog_index"),
  editComposition: (id: string, edit: CompositionEdit) => invoke<void>("edit_composition", { id, edit }),
  pieceOverlap: (id: string, kind: PieceKind, name: string, corporate: boolean) => invoke<Overlap[]>("piece_overlap", { id, kind, name, corporate }),
  copyToCorporateCatalog: (kind: PieceKind, name: string) => invoke<void>("copy_to_corporate_catalog", { kind, name }),
  removeFromProfile: (id: string, kind: PieceKind, name: string) => invoke<void>("remove_from_profile", { id, kind, name }),
  saveAssistantChanges: (id: string, files: FileProposal[], actions: ProposedAction[]) =>
    invoke<AssistantSaveReport>("save_assistant_changes", { id, files, actions }),
  validateLayer: (text: string) => invoke<string[]>("validate_layer", { text }),
  createProfile: (name: string, copyOf?: string) =>
    invoke<string>("create_profile", { name, copyOf: copyOf ?? null }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  activateProfile: (id: string | null) => invoke<void>("activate_profile", { id }),
  exportProfile: (id: string, file: string) => invoke<ExportReport>("export_profile", { id, file }),
  importBundle: (file: string, allowDowngrade = false) =>
    invoke<BundleImport>("import_bundle", { file, allowDowngrade }),
  inspectBundle: (file: string) => invoke<BundleInfo>("inspect_bundle", { file }),

  getPolicy: () => invoke<PolicyDetail>("get_policy"),
  exportPolicy: (file: string) => invoke<ExportReport>("export_policy", { file }),
  policyHistory: () => invoke<HistoryEntry[]>("policy_history"),
  policyDiff: (from: string, to: string | null = null) => invoke<VersionDiff>("policy_diff", { from, to }),
  restorePolicy: (id: string) => invoke<HistoryEntry | null>("restore_policy", { id }),
  exportPolicyVersion: (id: string, file: string) => invoke<ExportReport>("export_policy_version", { id, file }),

  libraryIndex: () => invoke<LibraryIndex>("library_index"),
  importSkills: (source: ImportSource, options: ImportOptions) =>
    invoke<ImportReport>("import_skills", { source, options }),
  approve: (id: string, replace: boolean, reason: string | null = null) =>
    invoke<string>("approve_quarantined", { id, replace, reason }),
  reject: (id: string) => invoke<void>("reject_quarantined", { id }),
  review: (id: string, agent: Provider) => invoke<AgentReview>("review_quarantined", { id, agent }),
  proposeCleanup: (id: string, agent: Provider, goal: string) =>
    invoke<CleanupProposal>("propose_cleanup", { id, agent, goal }),
  acceptCleanup: (id: string) => invoke<QuarantineItem>("accept_cleanup", { id }),
  discardCleanup: (id: string) => invoke<void>("discard_cleanup", { id }),
  removeSkill: (name: string) => invoke<void>("remove_skill", { name }),
  outdatedSkills: () => invoke<UpdateStatus[]>("outdated_skills"),
  updateSkill: (scope: Scope, name: string, mode: UpdateMode, commit: string | null = null) =>
    invoke<UpdateReport>("update_skill", { scope, name, mode, commit }),
  explainUpdate: (scope: Scope, name: string, commit: string, agent: Provider) =>
    invoke<AgentReview>("explain_update", { scope, name, commit, agent }),
  reviewerChoice: () => invoke<ReviewerChoice>("reviewer_choice"),

  getSecurity: () => invoke<SecurityDetail>("get_security"),
  setSecurity: (policy: SecurityPolicy) => invoke<void>("set_security", { policy }),
  /** El idioma del entorno actual; el de la ventana está en `window.ts`. */
  getLanguage: () => invoke<LanguageChoice>("get_language"),
  setLanguage: (language: Lang | null) => invoke<LanguageChoice>("set_language", { language }),
  proposeProfile: (id: string, request: string, agent: Provider) =>
    invoke<ProfileProposal>("propose_profile", { id, request, agent }),
  cancelAgent: () => invoke<void>("cancel_agent"),

  createPolicy: (name: string) => invoke<void>("create_policy", { name }),
  envStatus: () => invoke<EnvStatus>("env_status"),
  envSet: (name: string, value: string) => invoke<void>("env_set", { name, value }),
  envUnset: (name: string) => invoke<void>("env_unset", { name }),
  envUseFile: (file: string) => invoke<void>("env_use_file", { file }),
  discover: (prefix: string | null) => invoke<Discovery>("discover", { prefix }),
  adopt: (request: AdoptRequest) => invoke<AdoptReport>("adopt_config", { request }),

  browseTree: (root: string) => invoke<BrowseTree>("browse_tree", { root }),
  browsePreview: (root: string, relative: string) => invoke<FilePreview>("browse_preview", { root, relative }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  skillLocation: (name: string, path: string | null, corporate: boolean) =>
    invoke<string>("skill_location", { name, path, corporate }),
  quarantineLocation: (id: string) => invoke<string>("quarantine_location", { id }),
  convertNativeAgent: (agent: Agent) => invoke<AgentConversion>("convert_native_agent", { agent }),
  suggestedModels: () => invoke<Partial<Record<Provider, string[]>>>("suggested_models"),
  chatProfile: (id: string, base: string | null, history: ChatTurn[], message: string, attachments: ChatAttachments, agent: Provider) =>
    invoke<ChatReply>("chat_profile", { id, base, history, message, attachments, agent }),
  /** Lo mismo que recibiría el agente, sin llamarlo. */
  assistantEvidence: (id: string, attachments: ChatAttachments) => invoke<Evidence>("assistant_evidence", { id, attachments }),
  imageFromPath: (path: string) => invoke<ImageInput>("image_from_path", { path }),
  verifyProvider: (agent: Provider) => invoke<VerifyReport>("verify_provider", { agent }),
  openTerminal: (agent: Provider, dir: string) => invoke<void>("open_terminal", { agent, dir }),
  hookScript: (command: string) => invoke<string | null>("hook_script", { command }),
  /** Texto de un perfil o de la política (`id`), en esquema 1 o como composición resuelta. */
  parseLayer: (text: string, id?: string | null) => invoke<Layer>("parse_layer", { text, id: id ?? null }),
  verifyDelegation: (agent: Provider, target: DelegationTarget) =>
    invoke<DelegationReport>("verify_delegation", { agent, target }),
  nativeDefaults: () => invoke<NativeDefaults>("native_defaults"),
  instructionsPreview: (id: string | null, draft: Layer | null) =>
    invoke<InstructionsPreview[]>("instructions_preview", { id, draft }),
  getCanvas: (target: string) => invoke<CanvasLayout>("get_canvas", { target }),
  saveCanvas: (target: string, canvas: CanvasLayout) => invoke<void>("save_canvas", { target, canvas }),
  clearCanvas: (target: string) => invoke<void>("clear_canvas", { target }),
  analyzeProposal: (target: string, text: string) =>
    invoke<ProposalAnalysis>("analyze_proposal", { target, text }),
  mcpPreview: (server: Mcp) => invoke<Partial<Record<Provider, string>>>("mcp_preview", { server }),

  // Vista de pieza (docs/spec/20-vista-pieza.md). `target` es un perfil o `@policy`. La
  // interfaz nunca serializa YAML ni TOML: los campos y el texto se sincronizan aquí.
  readPiece: (target: string, kind: PieceKind, name: string) => invoke<PieceDoc>("read_piece", { target, kind, name }),
  pieceFields: (format: FileFormat, bodyKey: string | null, text: string) => invoke<FieldsReport>("piece_fields", { format, bodyKey, text }),
  /** `value` null quita la clave. */
  patchPieceText: (format: FileFormat, bodyKey: string | null, text: string, key: string, value: unknown) =>
    invoke<string>("patch_piece_text", { format, bodyKey, text, key, value }),
  setPieceBody: (format: FileFormat, bodyKey: string | null, text: string, body: string) =>
    invoke<string>("set_piece_body", { format, bodyKey, text, body }),
  /** Guarda los archivos de la pieza y, en la misma operación, los cambios de «En este perfil». */
  savePiece: (target: string, kind: PieceKind, name: string, writes: PieceWrite[], edits: CompositionEdit[], force: boolean) =>
    invoke<PieceSaveOutcome>("save_piece", { target, kind, name, writes, edits, force }),

  // Comando de terminal `reins` incluido en la app (docs/spec/22-distribucion-y-actualizaciones.md).
  cliStatus: () => invoke<CliStatus>("cli_status"),
  installCli: () => invoke<CliStatus>("install_cli"),
  uninstallCli: () => invoke<CliStatus>("uninstall_cli"),
};

/** Convierte cualquier rechazo en texto legible. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

/** Nombre visible de cada provider. */
export const providerName: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
};
