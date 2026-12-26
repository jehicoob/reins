// Asistente del Lienzo: barra flotante (⌘K) y panel con la conversación (shape §3.3).
//
// El agente solo propone. El núcleo analiza cada propuesta (archivos, conflictos, seguridad)
// y el panel lo enseña sobre el lienzo; guardar lo decide siempre la persona y aplicar pasa por
// la vista previa con respaldo. Una conversación por perfil o política: cambiar de ámbito no la
// borra. Ver docs/spec/09-asistente.md y 18-reglas-asistente.md.

import { useCallback, useEffect, useRef, useState } from "react";
import { envMemory, setEnvMemory } from "../env";
import { api, errorText, providerName } from "../api";
import { DiffView, count, tildePath } from "../components";
import { imagesFromPaste, MAX_IMAGES, pickImages, Thumbnails, useImageDrop } from "../attachments";
import { Markdown } from "../views/LazyMarkdown";
import type { AssistantSaveReport, Overlap, PieceKind, ChatTurn, Conflict, Evidence, FileArea, FileProposal, ImageInput, Problem, ProfileProposal, ProposalAnalysis, ProposedAction, Provider, RejectedProposal, VerifyReport } from "../types";
import { POLICY_ID } from "../types";
import { Icon } from "./Icon";
import type { GraphNode } from "./graph";
import { ProblemOutcome } from "./Problems";
import type { RunAction } from "./Problems";
import { ruleLabel } from "./RulesSheet";
import { tr } from "../i18n";

type ProposalState = "pending" | "saved" | "discarded";

/** Duplicado que la persona decidió quitar de un perfil personal. */
interface Removal {
  id: string;
  profile: string;
  kind: PieceKind;
  name: string;
}

interface Message {
  role: "user" | "assistant" | "error";
  text: string;
  proposal?: ProfileProposal;
  analysis?: ProposalAnalysis | null;
  analysisError?: string | null;
  state?: ProposalState;
  /** Archivos fuera del perfil y acciones de Reins propuestos, y su estado. */
  changes?: { files: FileProposal[]; actions: ProposedAction[] };
  changesState?: ProposalState;
  changesReport?: AssistantSaveReport;
  /** Guardado sin confirmación porque la persona desactivó esa garantía. */
  autoSaved?: boolean;
  images?: ImageInput[];
  skills?: string[];
  /** Problema al que responde (spec 24): se vuelve a comprobar al guardar. */
  problem?: Problem;
  /** La petición llevó contenido leído de los clientes: ya no se guarda nada sin confirmar. */
  foreign?: boolean;
  /** Permisos que impiden guardar lo propuesto. */
  denied?: { id: string; locked: boolean }[];
  /** Cuántas correcciones seguidas lleva la propuesta. */
  corrections?: number;
  /** El error salió al guardar, no al pedir. */
  saving?: boolean;
  /** Pieza que se puede abrir desde el mensaje («Abrir ‹pieza›»). */
  open?: { id: string; label: string };
}

/** Propuesta en discusión que el lienzo dibuja (o `null`). */
export interface LiveProposal {
  target: string;
  proposal: ProfileProposal;
  analysis: ProposalAnalysis | null;
}

/** Lo que llega del Inspector o del lienzo al abrir el asistente. */
export interface AskRequest {
  node?: GraphNode | null;
  conflict?: Conflict;
  /** Problema que se quiere resolver; su evidencia la reúne el núcleo. */
  problem?: Problem;
  /** Pieza que se conecta con diálogo (spec 19, «Cuándo pregunta y cuándo no»). `agent` es el
   * subagente de destino o `null` para el agente principal. */
  connect?: { kind: PieceKind; name: string; corporate: boolean; agent: string | null };
  /** Texto con el que se rellena la petición (por ejemplo, desde un aviso del lienzo). */
  draft?: string;
  token: number;
}

export type AssistantPhase = "idle" | "running" | "proposal" | "error";

const GITHUB = /https:\/\/github\.com\/[^\s)>\]]+/g;
const EXAMPLES = [
  tr("¿Qué conflictos o interferencias ves en mi configuración?", "What conflicts or interference do you see in my configuration?"),
  tr("¿Con qué modelo trabaja cada cliente y de dónde sale?", "Which model does each client work with, and where does it come from?"),
  tr("Añade un subagente que revise seguridad con Sonnet, sin solaparse con los que ya tengo", "Add a subagent that reviews security with Sonnet, without overlapping the ones I already have"),
  tr("Revisa la seguridad de mis skills y dime qué debería decidir", "Review the security of my skills and tell me what I should decide"),
];
const OP_TEXT = { added: tr("Añade", "Adds"), removed: tr("Quita", "Removes"), changed: tr("Cambia", "Changes") } as const;

/** Nodo del lienzo al que se refiere una fila de cambios del núcleo («Subagente X…»,
 * «Servidor MCP X…», «Skill X…», «Hook X…»), para ofrecer «Abrir» (spec 20, §2.1). */
function changeNode(text: string): string | null {
  const m = /^(Subagente|Subagent|Servidor MCP|MCP server|Skill|Hook) ([a-z0-9][a-z0-9-]*)/.exec(text);
  if (!m) return null;
  const kind = { Subagente: "agent", Subagent: "agent", "Servidor MCP": "mcp", "MCP server": "mcp", Skill: "skill", Hook: "hook" }[m[1]];
  return `${kind}:${m[2]}`;
}
const NOTICE_KEY = "reins.assistantNotice";

interface Props {
  open: boolean;
  /** Perfil o `@policy` sobre el que se conversa. */
  target: string | null;
  targetName: string;
  agents: Provider[];
  defaultAgent: Provider | null;
  /** Agente que fija la política: no se puede cambiar. */
  lockedAgent: Provider | null;
  /** Por qué no se puede pedir nada, si no se puede. */
  askBlocked: string | null;
  /** Problemas detectados ahora; `null` mientras se leen. */
  problems: Problem[] | null;
  /** Últimos informes de «Probar». */
  probes: VerifyReport[];
  onResolve: RunAction;
  /** Volver a detectar los problemas. */
  onRecheck: () => void;
  defaultWeb: boolean;
  ask: AskRequest | null;
  narrow: boolean;
  onOpen: () => void;
  /** Enlace «← pieza» cuando se pidió algo desde la vista de pieza. */
  back?: { label: string; run: () => void } | null;
  onClose: () => void;
  onPhase: (phase: AssistantPhase, agent: Provider | null, startedAt: number | null) => void;
  onProposal: (live: LiveProposal | null) => void;
  onSaved: (target: string) => void;
  onAdjust: (target: string, text: string) => void;
  onFiles: (analysis: ProposalAnalysis) => void;
  onReview: () => void;
  /** Cambios que aún no se han aplicado a los clientes (0: todo está al día). */
  pendingChanges: number;
  /** Abre la vista de una pieza del lienzo («Abrir ‹pieza›»); la conversación se conserva. */
  onOpenPiece?: (id: string) => void;
  /** Si el lienzo tiene ese nodo (solo se ofrece «Abrir» para piezas que existen). */
  hasPiece?: (id: string) => boolean;
  onRules: () => void;
  onOpenLibrary: () => void;
}

export function Assistant(props: Props) {
  const { open, target, targetName, agents, defaultAgent, lockedAgent, askBlocked, problems, probes, onResolve, onRecheck, defaultWeb, ask, narrow, back, onClose, onPhase, onProposal, onSaved, onAdjust, onFiles, onReview, pendingChanges, onOpenPiece, hasPiece, onRules, onOpenLibrary } = props;
  const [picked, setAgent] = useState<Provider | null>(null);
  const preferred = picked ?? defaultAgent;
  // El fijado por la política no se cambia por otro; uno elegido que ya no está, sí.
  const agent: Provider | null = lockedAgent ?? (preferred && agents.includes(preferred) ? preferred : agents[0] ?? null);
  // Conversaciones por entorno (spec 21): sobreviven al cambio de entorno, que vuelve a montar
  // la interfaz, mientras dure la ventana.
  const [threads, setThreads] = useState<Record<string, Message[]>>(() => envMemory("assistant.threads", {}));
  useEffect(() => setEnvMemory("assistant.threads", threads), [threads]);
  const [draft, setDraft] = useState("");
  const [running, setRunning] = useState<number | null>(null);
  const [now, setNow] = useState(Date.now());
  const [confirming, setConfirming] = useState<number | null>(null);
  const [confirmingChanges, setConfirmingChanges] = useState<number | null>(null);
  const [connect, setConnect] = useState<AskRequest["connect"] | null>(null);
  // Duplicados que se quitan al guardar la propuesta del asistente, por conversación.
  const [removals, setRemovals] = useState<Record<string, Removal[]>>({});
  const [decided, setDecided] = useState<Record<number, boolean>>({});
  const [images, setImages] = useState<ImageInput[]>([]);
  const [web, setWeb] = useState(defaultWeb);
  const [attached, setAttached] = useState<Record<string, string[]>>({});
  const [about, setAbout] = useState<string | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [evidence, setEvidence] = useState<Evidence | null>(null);
  const [evidenceError, setEvidenceError] = useState<string | null>(null);
  // Última petición que escribió Reins: al llegar otra se sustituye, pero no lo que escribió la
  // persona.
  const written = useRef("");
  const [importing, setImporting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [importedLinks, setImportedLinks] = useState<Set<string>>(new Set());
  const [firstUse, setFirstUse] = useState(() => {
    try {
      return localStorage.getItem(NOTICE_KEY) !== "1";
    } catch {
      return true;
    }
  });
  const title = useRef<HTMLHeadingElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);

  // El campo crece con el texto (hasta el máximo del CSS) para que se lea entero.
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [draft, open]);
  const end = useRef<HTMLDivElement>(null);

  const skills = target ? (attached[target] ?? []) : [];
  const messages = target ? (threads[target] ?? []) : [];
  const links = [...new Set(draft.match(GITHUB) ?? [])].filter((l) => !importedLinks.has(l));
  const addImages = useCallback((more: ImageInput[]) => setImages((list) => [...list, ...more].slice(0, MAX_IMAGES)), []);
  const showError = useCallback((text: string) => setNotice(text), []);
  useImageDrop(open, addImages, showError);

  useEffect(() => setWeb(defaultWeb), [defaultWeb]);

  useEffect(() => {
    if (running === null) return;
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, [running]);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [messages.length, running, evidence]);

  useEffect(() => {
    if (open) input.current?.focus({ preventScroll: true });
  }, [open]);

  // Petición desde el Inspector: pieza o conflicto adjunto como contexto.
  useEffect(() => {
    if (!ask) return;
    if (ask.connect) {
      setConnect(ask.connect);
      setAbout(null);
      setDraft("");
      return;
    }
    if (ask.problem) {
      const request = ask.problem.request ?? "";
      const previous = written.current;
      written.current = request;
      setAbout(null);
      setProblem(ask.problem);
      setDraft((own) => (own.trim() && own !== previous ? `${request}\n\n${own}` : request));
    } else if (ask.draft) {
      setAbout(null);
      setDraft(ask.draft);
    } else if (ask.conflict) {
      setAbout(null);
      setDraft(tr(`Resuelve este conflicto con el cambio mínimo: ${ask.conflict.message} ${ask.conflict.hint}`, `Resolve this conflict with the smallest change: ${ask.conflict.message} ${ask.conflict.hint}`));
    } else if (ask.node) {
      setAbout(`${ask.node.name}`);
      setDraft("");
    }
    window.setTimeout(() => input.current?.focus(), 0);
  }, [ask]);

  // El problema adjunto es del ámbito en el que se pidió.
  useEffect(() => setProblem(null), [target]);

  // Antes de enviar se enseña qué contenido de los clientes viaja y a qué proveedor (spec 24, 6).
  useEffect(() => {
    setEvidence(null);
    setEvidenceError(null);
    if (!problem || !target) return;
    let live = true;
    api
      .assistantEvidence(target, { skills: [], web: false, images: [], problems: [problem.id], probes })
      .then((e) => live && setEvidence(e))
      .catch((err) => live && setEvidenceError(errorText(err)));
    return () => {
      live = false;
    };
  }, [problem, target, probes, problems]);

  // Si se resolvió por otra vía, deja de estar adjunto.
  useEffect(() => {
    if (!problem || !problems || problems.some((p) => p.id === problem.id)) return;
    setProblem(null);
    setDraft((own) => (own === written.current ? "" : own));
    setNotice(tr("El problema adjunto ya no se detecta.", "The attached problem is no longer detected."));
  }, [problem, problems]);

  // Propuesta pendiente más reciente → el lienzo la dibuja.
  const pendingIndex = (() => {
    for (let i = messages.length - 1; i >= 0; i--) if (messages[i].proposal && messages[i].state === "pending") return i;
    return -1;
  })();
  const pending = pendingIndex >= 0 ? messages[pendingIndex] : null;
  useEffect(() => {
    onProposal(pending && target ? { target, proposal: pending.proposal!, analysis: pending.analysis ?? null } : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pending?.proposal, pending?.analysis, target]);

  const lastError = messages.length > 0 && messages[messages.length - 1].role === "error";
  const pendingSkills = messages.some((m) => m.changesState === "pending");
  useEffect(() => {
    onPhase(running !== null ? "running" : pending || pendingSkills ? "proposal" : lastError ? "error" : "idle", agent, running);
  }, [running, pending, pendingSkills, lastError, agent, onPhase]);

  const base = pending?.proposal?.text ?? null;

  async function importLinks() {
    if (!target) return;
    setImporting(true);
    setNotice(null);
    const names: string[] = [];
    const problems: string[] = [];
    for (const url of links) {
      try {
        const report = await api.importSkills({ kind: "url", url }, { scope: null, attach_to: null, on_conflict: "keep" });
        names.push(...report.installed, ...report.quarantined);
        report.skipped.forEach((s) => problems.push(`${s.name}: ${s.reason}`));
      } catch (err) {
        problems.push(`${url}: ${errorText(err)}`);
      }
    }
    setAttached((all) => ({ ...all, [target]: [...new Set([...(all[target] ?? []), ...names])] }));
    setImportedLinks((set) => new Set([...set, ...links]));
    setNotice([names.length > 0 ? tr(`Adjuntadas para leer: ${names.join(", ")}. Están en la biblioteca o en cuarentena, sin añadirse a ningún perfil.`, `Attached for reading: ${names.join(", ")}. They are in the library or in quarantine, not added to any profile.`) : "", ...problems].filter(Boolean).join(" "));
    setImporting(false);
  }

  async function send(text: string, extra: { problem?: Problem; fix?: number } = {}) {
    if (!agent || askBlocked || !target || !text.trim() || running !== null) return;
    const asked = extra.problem ?? problem ?? undefined;
    // «Corregir» devuelve la propuesta rechazada; el núcleo recalcula sus errores.
    const wrong = extra.fix !== undefined ? messages[extra.fix] : undefined;
    const rejected: RejectedProposal | null = wrong
      ? { text: wrong.proposal && wrong.proposal.problems.length > 0 ? wrong.proposal.text : null, files: wrong.changes?.files ?? [], actions: wrong.changes?.actions ?? [] }
      : null;
    const corrections = wrong ? (wrong.corrections ?? 0) + 1 : 0;
    const message = about ? tr(`[Sobre la pieza «${about}»] ${text}`, `[About the piece “${about}”] ${text}`) : text;
    const sentImages = images;
    const sentSkills = skills;
    const history: ChatTurn[] = messages
      .filter((m) => m.role !== "error")
      .map((m) => ({
        role: m.role as "user" | "assistant",
        text: [
          m.text,
          m.proposal ? tr("[propuso un perfil completo]", "[proposed a complete profile]") : "",
          m.changes ? tr(`[propuso: ${[...m.changes.files.map((f) => `${f.area} ${f.target}`), ...m.changes.actions.map((a) => a.summary)].join("; ")}]`, `[proposed: ${[...m.changes.files.map((f) => `${f.area} ${f.target}`), ...m.changes.actions.map((a) => a.summary)].join("; ")}]`) : "",
        ]
          .filter(Boolean)
          .join("\n"),
      }));
    const thread = target;
    const push = (m: Message) => setThreads((all) => ({ ...all, [thread]: [...(all[thread] ?? []), m] }));
    push({ role: "user", text: message, images: sentImages, skills: sentSkills, problem: asked });
    setDraft("");
    setImages([]);
    setAbout(null);
    const startedAt = Date.now();
    setNow(startedAt);
    setRunning(startedAt);
    try {
      const attachments = { skills: sentSkills, web, images: sentImages, problems: asked ? [asked.id] : [], probes, rejected };
      const reply = await api.chatProfile(thread, rejected?.text ? null : base, history, message, attachments, agent);
      // Una propuesta nueva sustituye a la anterior sin guardar.
      const files = reply.files ?? [];
      const actions = reply.actions ?? [];
      const hasChanges = files.length > 0 || actions.length > 0;
      setThreads((all) => ({
        ...all,
        [thread]: (all[thread] ?? []).map((m) => ({
          ...m,
          state: reply.proposal && m.state === "pending" ? ("discarded" as const) : m.state,
          // Resolver un problema no descarta los archivos que ya estaban por guardar.
          changesState: hasChanges && m.changesState === "pending" && (!asked || m.problem?.id === asked.id) ? ("discarded" as const) : m.changesState,
        })),
      }));
      // Lo que no cupo entero no se envió: se dice, para que nadie crea que el agente lo leyó.
      const notSent = reply.not_sent ?? [];
      const notSentText = notSent.length > 0 ? tr(`\n\n_No se le envió entero (no cabe en una petición y nunca se recorta): ${notSent.join(", ")}. Si necesitas que lo lea, habla de menos archivos a la vez._`, `\n\n_Not sent in full (it does not fit in one request and is never trimmed): ${notSent.join(", ")}. If you need it to read them, discuss fewer files at once._`) : "";
      push({
        role: "assistant",
        text: (reply.reply || (reply.proposal || hasChanges ? tr("Propongo este cambio.", "I propose this change.") : tr("(sin respuesta)", "(no answer)"))) + notSentText,
        proposal: reply.proposal ?? undefined,
        analysis: reply.analysis,
        analysisError: reply.analysis_error,
        state: reply.proposal ? "pending" : undefined,
        changes: hasChanges ? { files, actions } : undefined,
        changesState: hasChanges ? "pending" : undefined,
        problem: asked,
        foreign: reply.foreign,
        denied: reply.denied,
        corrections,
      });
      if (asked) onRecheck();
      // Garantía «confirm» desactivada: se guarda solo lo que no tiene problemas ni decisiones
      // de seguridad pendientes, con el mismo respaldo.
      // Con contenido ajeno en la conversación se confirma siempre: podría haber influido en el
      // agente (spec 24, 7).
      if (reply.confirm === false && !messages.some((m) => m.foreign)) {
        const index = messages.length + 1;
        const blocking = reply.analysis?.security.some((x) => x.needs_decision) ?? false;
        if (reply.proposal && reply.proposal.problems.length === 0 && !blocking) await save(index, reply.proposal, thread, true);
        const clean = files.every((f) => f.problems.length === 0) && actions.every((a) => a.problems.length === 0);
        if (hasChanges && clean) await saveChanges(index, files, actions, thread, true);
      }
    } catch (err) {
      push({ role: "error", text: errorText(err) });
    } finally {
      setRunning(null);
    }
  }

  const setState = (index: number, state: ProposalState) => {
    if (!target) return;
    setThreads((all) => ({ ...all, [target]: (all[target] ?? []).map((m, i) => (i === index ? { ...m, state } : m)) }));
  };

  const patch = (thread: string, index: number, change: Partial<Message>) =>
    setThreads((all) => ({ ...all, [thread]: (all[thread] ?? []).map((m, i) => (i === index ? { ...m, ...change } : m)) }));
  const fail = (thread: string, err: unknown) => setThreads((all) => ({ ...all, [thread]: [...(all[thread] ?? []), { role: "error", text: errorText(err), saving: true }] }));

  async function save(index: number, proposal: ProfileProposal, thread = target, auto = false) {
    if (!thread) return;
    setConfirming(null);
    try {
      // El mismo comando guarda perfiles y la política (`@policy`), conservando el texto.
      await api.saveProfileText(thread, proposal.text);
      patch(thread, index, { state: "saved", autoSaved: auto });
      await runRemovals(thread);
      onSaved(thread);
    } catch (err) {
      fail(thread, err);
    }
  }

  /** Quita los duplicados pendientes de la conversación (después de guardar su propuesta). */
  async function runRemovals(thread: string, list: Removal[] = removals[thread] ?? []) {
    if (list.length === 0) return;
    setRemovals((all) => ({ ...all, [thread]: [] }));
    const done: string[] = [];
    for (const r of list) {
      try {
        await api.removeFromProfile(r.id, r.kind, r.name);
        done.push(tr(`«${r.name}» de «${r.profile}»`, `“${r.name}” from “${r.profile}”`));
        onSaved(r.id);
      } catch (err) {
        fail(thread, err);
      }
    }
    if (done.length > 0) setThreads((all) => ({ ...all, [thread]: [...(all[thread] ?? []), { role: "assistant", text: tr(`Quitado del perfil personal para que no quede duplicado: ${done.join(", ")}.`, `Removed from the personal profile so it is not duplicated: ${done.join(", ")}.`) }] }));
  }

  async function saveChanges(index: number, files: FileProposal[], actions: ProposedAction[], thread = target, auto = false) {
    if (!thread) return;
    setConfirmingChanges(null);
    try {
      const report = await api.saveAssistantChanges(thread, files, actions);
      patch(thread, index, { changesState: "saved", changesReport: report, autoSaved: auto });
      // Si la respuesta no trae perfil, la conexión va en estos cambios: se quitan aquí.
      if (!threads[thread]?.[index]?.proposal) await runRemovals(thread);
      onSaved(thread);
      // La acción «apply» abre «Cambios»: aplicar a los clientes siempre pasa por su vista previa.
      if (report.apply_requested) onReview();
    } catch (err) {
      fail(thread, err);
    }
  }

  const elapsed = running !== null ? Math.max(0, Math.floor((now - running) / 1000)) : 0;
  const agentName = agent ? providerName[agent] : tr("el agente", "the agent");
  const noAgent = askBlocked !== null;

  return (
    <section
      className="lz-panel lz-asst"
      hidden={!open}
      aria-labelledby="lz-asst-title"
      role={narrow ? "dialog" : "region"}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="lz-a-head">
        {back && (
          <button type="button" className="lz-back" onClick={back.run}>
            <Icon name="chev" /> {back.label}
          </button>
        )}
        <h2 id="lz-asst-title" ref={title} tabIndex={-1}>
          {tr("Asistente ", "Assistant ")}<span className="lz-muted" style={{ fontWeight: 400 }}>· {targetName}</span>
        </h2>
        {(agents.length > 1 || lockedAgent) && (
          <select aria-label={tr("Agente", "Agent")} value={agent ?? ""} disabled={!!lockedAgent} title={lockedAgent ? tr("Lo fija la política", "Set by the policy") : undefined} onChange={(e) => setAgent(e.target.value as Provider)}>
            {(lockedAgent ? [lockedAgent] : agents).map((p) => (
              <option key={p} value={p}>
                {providerName[p]}
                {lockedAgent ? tr(" · política", " · policy") : ""}
              </option>
            ))}
          </select>
        )}
        <button type="button" className="lz-btn icon" aria-label={tr("Reglas del asistente", "Assistant rules")} title={tr("Reglas del asistente", "Assistant rules")} onClick={onRules}>
          <Icon name="gear" size={16} />
        </button>
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar el asistente", "Close the assistant")} onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>

      <div className="lz-a-body" aria-live="polite">
        {firstUse && (
          <div className="lz-notice">
            {tr("El asistente envía tu perfil a ", "The assistant sends your profile to ")}{agentName}{tr(" con tu cuenta, sin valores de secretos salvo que lo permitas. Propone cambios en todo lo que gestiona Reins; Reins los valida y los escribe con respaldo tras tu confirmación. Qué puede cambiar y sus garantías se ajustan en «Reglas del asistente».", " with your account, without secret values unless you allow it. It proposes changes to everything Reins manages; Reins validates them and writes them with a backup after you confirm. What it can change and its safeguards are set in “Assistant rules”.")}
            <div className="lz-actions" style={{ marginTop: 8 }}>
              <button
                type="button"
                className="lz-link"
                onClick={() => {
                  setFirstUse(false);
                  try {
                    localStorage.setItem(NOTICE_KEY, "1");
                  } catch {
                    // Sin almacenamiento: el aviso vuelve a salir la próxima vez.
                  }
                }}
              >
                {tr("Entendido", "Got it")}
              </button>
            </div>
          </div>
        )}
        {noAgent && <div className="lz-note warn"><Icon name="tri" /><div className="grow">{askBlocked}</div></div>}
        {connect && target && (
          <ConnectCard
            key={`${connect.kind}:${connect.name}:${connect.agent ?? "main"}`}
            request={connect}
            target={target}
            targetName={targetName}
            canAsk={!!agent && !noAgent && running === null}
            onAsk={async (message, chosen) => {
              try {
                // En la política, la pieza personal se copia antes a su catálogo para que la
                // propuesta del asistente se pueda resolver.
                if (target === POLICY_ID && !connect.corporate) await api.copyToCorporateCatalog(connect.kind, connect.name);
              } catch (err) {
                fail(target, err);
                return;
              }
              setRemovals((all) => ({ ...all, [target]: chosen }));
              setConnect(null);
              send(message);
            }}
            onDirect={async (exclusive, codex, chosen) => {
              try {
                await api.editComposition(target, { op: "connect", kind: connect.kind, name: connect.name, to: connect.agent, exclusive, codex, corporate: connect.corporate });
                setConnect(null);
                await runRemovals(target, chosen);
                // Aviso con «Abrir ‹pieza›»: el subagente de destino, o la pieza si va al principal.
                const openId = connect.agent ? `agent:${connect.agent}` : `${connect.kind}:${connect.name}`;
                setThreads((all) => ({
                  ...all,
                  [target]: [...(all[target] ?? []), { role: "assistant", text: tr(`Conectado: «${connect.name}» ${connect.agent ? `a «${connect.agent}»` : "al agente principal"}. Falta aplicar.`, `Connected: “${connect.name}” ${connect.agent ? `to “${connect.agent}”` : "to the main agent"}. Not applied yet.`), open: { id: openId, label: connect.agent ?? connect.name } }],
                }));
                onSaved(target);
              } catch (err) {
                fail(target, err);
              }
            }}
            onCancel={() => setConnect(null)}
          />
        )}
        {messages.length === 0 && !noAgent && (
          <div>
            <p className="lz-muted" style={{ fontSize: 13, marginBottom: 10 }}>
              {tr("Pide un cambio, una revisión de seguridad o que te explique algo. Prueba con:", "Ask for a change, a security review or an explanation. Try:")}
            </p>
            {EXAMPLES.map((example) => (
              <button key={example} type="button" className="lz-example" disabled={!agent || !target} onClick={() => send(example)}>
                {example}
              </button>
            ))}
          </div>
        )}
        {messages.map((m, index) =>
          m.role === "user" ? (
            <div key={index} className="lz-umsg">
              {m.text}
              <Thumbnails images={m.images ?? []} />
              {m.problem && <div className="lz-hint">{tr("Sobre: ", "About: ")}{m.problem.message}</div>}
              {m.skills && m.skills.length > 0 && <div className="lz-hint">{tr("Con: ", "With: ")}{m.skills.join(", ")}</div>}
            </div>
          ) : m.role === "error" ? (
            <div key={index} className="lz-note err" role="alert">
              <Icon name="error" />
              <div className="grow">
                {m.text}
                <div className="lz-actions" style={{ marginTop: 6 }}>
                  <button type="button" className="lz-link" onClick={() => {
                    const lastUser = [...messages].reverse().find((x) => x.role === "user");
                    if (lastUser) send(lastUser.text, { problem: lastUser.problem });
                  }}>
                    {m.saving ? tr("Volver a pedir con el contenido actual", "Ask again with the current content") : tr("Reintentar", "Try again")}
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div key={index} className="lz-amsg">
              <Markdown text={m.text} />
              {m.open && onOpenPiece && hasPiece?.(m.open.id) && (
                <button type="button" className="lz-link" onClick={() => onOpenPiece(m.open!.id)}>
                  {tr("Abrir ", "Open ")}{m.open.label}
                </button>
              )}
              <InvalidNote
                message={m}
                busy={running !== null || noAgent}
                onFix={() => void send(tr("Corrige tu propuesta anterior: no se puede guardar por los errores que te indico.", "Fix your previous proposal: it cannot be saved because of the errors listed."), { problem: m.problem, fix: index })}
                onRestart={() => {
                  if (target) setThreads((all) => ({ ...all, [target]: [] }));
                }}
                onRules={onRules}
              />
              {m.proposal && (
                <ProposalCard
                  index={index}
                  message={m}
                  targetName={targetName}
                  narrow={narrow}
                  confirming={confirming === index}
                  decided={!!decided[index]}
                  onDecide={() => setDecided((d) => ({ ...d, [index]: true }))}
                  onConfirm={() => setConfirming(index)}
                  onCancelConfirm={() => setConfirming(null)}
                  onSave={() => save(index, m.proposal!)}
                  onDiscard={() => setState(index, "discarded")}
                  onAdjust={() => target && onAdjust(target, m.proposal!.text)}
                  onFiles={() => m.analysis && onFiles(m.analysis)}
                  onReview={onReview}
                  pendingChanges={pendingChanges}
                  onOpenLibrary={onOpenLibrary}
                  openPiece={onOpenPiece && hasPiece ? (id) => (hasPiece(id) ? () => onOpenPiece(id) : null) : () => null}
                />
              )}
              {m.changes && (
                <ChangesCard
                  files={m.changes.files}
                  actions={m.changes.actions}
                  state={m.changesState ?? "pending"}
                  report={m.changesReport}
                  autoSaved={!!m.autoSaved}
                  confirming={confirmingChanges === index}
                  onConfirm={() => setConfirmingChanges(index)}
                  onCancelConfirm={() => setConfirmingChanges(null)}
                  onSave={() => saveChanges(index, m.changes!.files, m.changes!.actions)}
                  onDiscard={() => target && patch(target, index, { changesState: "discarded" })}
                  onReview={onReview}
                  pendingChanges={pendingChanges}
                />
              )}
              {m.problem && target && (m.state === "saved" || m.changesState === "saved") && (
                <ProblemOutcome problem={m.problem} target={target} problems={problems} probes={probes} run={onResolve} askBlocked={askBlocked} />
              )}
            </div>
          ),
        )}
        {running !== null && (
          <div className="lz-run" role="status">
            <span>
              {tr("Esperando a ", "Waiting for ")}<b>{agentName}</b> · {elapsed} s
            </span>
            <button type="button" className="lz-link muted" onClick={() => api.cancelAgent()}>
              {tr("Cancelar", "Cancel")}
            </button>
          </div>
        )}
        <div ref={end} />
      </div>

      <form
        className="lz-a-foot"
        onSubmit={(e) => {
          e.preventDefault();
          send(draft);
        }}
      >
        {links.length > 0 && (
          <div className="lz-gh">
            {tr("Para evaluar una skill de GitHub, impórtala: el agente leerá sus archivos reales. Queda en la biblioteca o en cuarentena, sin añadirse a ningún perfil. En un repositorio grande, enlaza la carpeta de la skill.", "To evaluate a skill from GitHub, import it: the agent will read its actual files. It stays in the library or in quarantine, not added to any profile. For a large repository, link to the skill's folder.")}
            <div className="lz-actions" style={{ marginTop: 6 }}>
              <button type="button" className="lz-btn line" disabled={importing} onClick={importLinks}>
                {importing ? tr("Importando…", "Importing…") : tr("Importar y adjuntar", "Import and attach")}
              </button>
            </div>
          </div>
        )}
        {notice && <p className="lz-hint" style={{ marginTop: 0, marginBottom: 8 }}>{notice}</p>}
        {problem && (
          <EvidenceNote evidence={evidence} error={evidenceError} agentName={agentName} />
        )}
        {(about || problem || skills.length > 0) && (
          <div className="lz-chips">
            {problem && (
              <span className="lz-chip lz-chip-problem" title={problem.message}>
                <span className="tx">{tr("Problema: ", "Problem: ")}{problem.message}</span>
                <button
                  type="button"
                  aria-label={tr("Quitar el problema", "Remove the problem")}
                  onClick={() => {
                    setProblem(null);
                    setDraft((own) => (own === written.current ? "" : own));
                  }}
                >
                  <Icon name="x" />
                </button>
              </span>
            )}
            {about && (
              <span className="lz-chip">
                {tr("Sobre ", "About ")}{about}
                <button type="button" aria-label={tr("Quitar la pieza", "Remove the piece")} onClick={() => setAbout(null)}>
                  <Icon name="x" />
                </button>
              </span>
            )}
            {skills.map((name) => (
              <span key={name} className="lz-chip">
                {name}
                <button type="button" aria-label={tr(`Quitar ${name}`, `Remove ${name}`)} onClick={() => target && setAttached((all) => ({ ...all, [target]: (all[target] ?? []).filter((n) => n !== name) }))}>
                  <Icon name="x" />
                </button>
              </span>
            ))}
          </div>
        )}
        <Thumbnails images={images} onRemove={(i) => setImages((list) => list.filter((_, j) => j !== i))} />
        <div className="lz-composer">
          <label className="lz-sr" htmlFor="lz-asst-input">
            {tr("Mensaje para el asistente", "Message to the assistant")}
          </label>
          <textarea
            id="lz-asst-input"
            ref={input}
            rows={1}
            value={draft}
            disabled={noAgent}
            placeholder={tr("Pide un cambio, pregunta o pega un enlace o una imagen", "Ask for a change, ask a question, or paste a link or an image")}
            onChange={(e) => setDraft(e.target.value)}
            onPaste={(e) => {
              imagesFromPaste(e).then((more) => more.length > 0 && addImages(more)).catch((err) => setNotice(errorText(err)));
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send(draft);
              }
            }}
          />
          <button type="submit" className="lz-btn primary" disabled={running !== null || noAgent || !agent || !target || !draft.trim()}>
            {tr("Enviar", "Send")}
          </button>
        </div>
        <div className="lz-a-meta">
          <label>
            <input type="checkbox" checked={web} onChange={(e) => setWeb(e.target.checked)} />
            {tr("Leer enlaces y buscar en la web", "Read links and search the web")}
          </label>
          <span style={{ display: "inline-flex", gap: 12 }}>
            <button type="button" className="lz-link muted" disabled={images.length >= MAX_IMAGES} onClick={() => pickImages().then(addImages).catch((err) => setNotice(errorText(err)))}>
              {tr("Adjuntar imagen", "Attach image")}
            </button>
            {messages.length > 0 && (
              <button type="button" className="lz-link muted" disabled={running !== null} onClick={() => target && setThreads((all) => ({ ...all, [target]: [] }))}>
                {tr("Nueva conversación", "New conversation")}
              </button>
            )}
          </span>
        </div>
      </form>
    </section>
  );
}

/** Qué contenido de los clientes acompaña a la petición, a quién va y el texto exacto. */
function EvidenceNote({ evidence, error, agentName }: { evidence: Evidence | null; error: string | null; agentName: string }) {
  if (error) return <p className="lz-hint" style={{ margin: "0 0 8px" }}>{tr("No se pudo preparar la evidencia: ", "Could not prepare the evidence: ")}{error}</p>;
  if (!evidence) return null;
  const file = (path: string) => path.split(/[\\/]/).pop();
  const what = evidence.sources.map((s) => tr(`${s.label} (${file(s.path)})${s.withheld ? ", que no se envía" : s.hidden > 0 ? `, con ${s.hidden} ${s.hidden === 1 ? "valor oculto" : "valores ocultos"}` : ""}`, `${s.label} (${file(s.path)})${s.withheld ? ", which is not sent" : s.hidden > 0 ? `, with ${s.hidden} ${s.hidden === 1 ? "hidden value" : "hidden values"}` : ""}`));
  return (
    <details className="lz-evidence">
      <summary>
        {what.length > 0 ? tr(`Se envía a ${agentName}, leído de tus clientes: ${what.join("; ")}. `, `Sent to ${agentName}, read from your clients: ${what.join("; ")}. `) : tr(`Se envía a ${agentName} el problema y sus piezas de Reins; nada leído de los clientes. `, `The problem and its Reins pieces are sent to ${agentName}; nothing read from the clients. `)}
        <span className="more">{tr("Ver lo que se envía", "See what is sent")}</span>
      </summary>
      <div className="in">
        {evidence.sources.map((s) => (
          <p key={`${s.path}-${s.label}`}>
            <span className="lz-mono">{tildePath(s.path)}</span>
            {s.withheld ? tr(` · no se envía: ${s.withheld}`, ` · not sent: ${s.withheld}`) : ""}
          </p>
        ))}
        <pre>{evidence.text}</pre>
      </div>
    </details>
  );
}

/** Por qué no se puede guardar lo propuesto y qué hacer: corregirlo, cambiar un permiso o
 * empezar de nuevo (spec 24, 4.10). Nunca reintenta solo. */
function InvalidNote({ message, busy, onFix, onRestart, onRules }: { message: Message; busy: boolean; onFix: () => void; onRestart: () => void; onRules: () => void }) {
  const pending = message.state === "pending" || message.changesState === "pending";
  const errors = [
    ...(message.state === "pending" ? message.proposal?.problems ?? [] : []),
    ...(message.changesState === "pending" && message.changes
      ? [
          ...message.changes.files.flatMap((f) => f.problems.map((p) => `${f.target}: ${p}`)),
          ...message.changes.actions.flatMap((a) => a.problems.map((p) => `${a.summary}: ${p}`)),
        ]
      : []),
  ];
  if (!pending || errors.length === 0) return null;
  const denied = message.denied ?? [];
  return (
    <div className="lz-note err" style={{ marginTop: 10 }}>
      <Icon name="error" />
      <div className="grow">
        {tr("No se puede guardar: ", "Cannot be saved: ")}{errors.join("; ")}.
        {denied.length > 0 && (
          <p className="lz-hint" style={{ margin: "4px 0 0" }}>
            {denied.map((d) => tr(`«${ruleLabel(d.id)}» ${d.locked ? "lo fija la política: pídelo a quien la mantiene" : "está desactivado en tus reglas"}`, `“${ruleLabel(d.id)}” ${d.locked ? "is set by the policy: ask whoever maintains it" : "is turned off in your rules"}`)).join("; ")}.
          </p>
        )}
        <div className="lz-actions" style={{ marginTop: 6 }}>
          {denied.length > 0 ? (
            <button type="button" className="lz-btn line" onClick={onRules}>
              {tr("Abrir reglas del asistente", "Open assistant rules")}
            </button>
          ) : (
            <button type="button" className="lz-btn line" disabled={busy} onClick={onFix}>
              {tr("Corregir", "Fix")}
            </button>
          )}
          {(message.corrections ?? 0) >= 2 && (
            <button type="button" className="lz-link" disabled={busy} onClick={onRestart}>
              {tr("Descartar y empezar de nuevo", "Discard and start over")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/** Tarjeta de una propuesta: cambios, seguridad, conflictos y acciones. */
function ProposalCard({
  index,
  message,
  targetName,
  narrow,
  confirming,
  decided,
  onDecide,
  onConfirm,
  onCancelConfirm,
  onSave,
  onDiscard,
  onAdjust,
  onFiles,
  onReview,
  pendingChanges,
  onOpenLibrary,
  openPiece,
}: {
  index: number;
  message: Message;
  targetName: string;
  narrow: boolean;
  confirming: boolean;
  decided: boolean;
  onDecide: () => void;
  onConfirm: () => void;
  onCancelConfirm: () => void;
  onSave: () => void;
  onDiscard: () => void;
  onAdjust: () => void;
  onFiles: () => void;
  onReview: () => void;
  pendingChanges: number;
  onOpenLibrary: () => void;
  /** Acción «Abrir» para el nodo de una fila, o `null` si no existe en el lienzo. */
  openPiece: (id: string) => (() => void) | null;
}) {
  const p = message.proposal!;
  const a = message.analysis;
  const valid = p.problems.length === 0;
  const blocking = a?.security.filter((s) => s.needs_decision) ?? [];
  const needsDecision = blocking.length > 0 && !decided;
  const changes = p.changes ?? [];
  const reasonId = `lz-prop-reason-${index}`;

  if (message.state === "discarded") return <p className="lz-hint">{tr("Propuesta descartada.", "Proposal discarded.")}</p>;
  if (message.state === "saved")
    return (
      <div className="lz-note ok plain">
        <Icon name="check" />
        <div className="grow">
          {tr("Guardada en «", "Saved in “")}{targetName}{tr("»", "”")}{message.autoSaved ? tr(" sin confirmación (garantía desactivada)", " without confirmation (safeguard turned off)") : ""}.{" "}
          {pendingChanges > 0 ? tr("Aún no se ha escrito nada en Claude Code ni en Codex.", "Nothing has been written to Claude Code or Codex yet.") : tr("Ya está aplicada en Claude Code y Codex.", "It is already applied in Claude Code and Codex.")}
          {pendingChanges > 0 && (
            <div className="lz-actions" style={{ marginTop: 6 }}>
              <button type="button" className="lz-btn primary" onClick={onReview}>
                {tr("Revisar y aplicar", "Review and apply")}
              </button>
            </div>
          )}
        </div>
      </div>
    );

  const decisionBlock = blocking.length > 0 && (
    <div className="lz-ask1" id={reasonId}>
      <Icon name="tri" />
      <span className="q">
        {decided
          ? tr(`Decidido: lo has revisado (${blocking.map((s) => s.name).join(", ")}).`, `Decided: you have reviewed it (${blocking.map((s) => s.name).join(", ")}).`)
          : tr(`Antes de guardar: ${blocking.map((s) => `${s.name} (${s.state})`).join(", ")} tiene hallazgos de seguridad que debes revisar.`, `Before saving: ${blocking.map((s) => `${s.name} (${s.state})`).join(", ")} has security findings you need to review.`)}
      </span>
      {!decided && (
        <>
          <button type="button" className="lz-btn line" onClick={onDecide}>
            {tr("Lo he revisado", "I have reviewed it")}
          </button>
          <button type="button" className="lz-link" onClick={onOpenLibrary}>
            {tr("Revisar en Biblioteca", "Review in Library")}
          </button>
        </>
      )}
    </div>
  );

  const analysisBlock = a && (
    <>
      {a.security.map((s) => (
        <details key={s.name} className="lz-fold">
          <summary>
            <Icon name={s.needs_decision ? "tri" : s.findings.length ? "ring" : "check"} />
            {tr("Seguridad de ", "Security of ")}{s.name}: {s.findings.length === 0 ? s.state : `${count(s.findings.length, tr("hallazgo", "finding"), tr("hallazgos", "findings"))} · ${s.state}`}
          </summary>
          <div className="in">
            {s.findings.length === 0 ? (
              <p>{/^(sin analizar|not scanned)/.test(s.state) ? tr("Sin analizar: impórtala a la biblioteca para que Reins la revise.", "Not scanned: import it into the library so Reins can check it.") : tr("Sin hallazgos de las reglas automáticas.", "No findings from the automatic rules.")}</p>
            ) : (
              <ul className="lz-cl">
                {s.findings.map((f, i) => (
                  <li key={i}>
                    <span className="lz-mono">{f.file}{f.line ? `:${f.line}` : ""}</span> · {f.message}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </details>
      ))}
      {(a.introduced.length > 0 || a.resolved.length > 0 || a.remaining.length > 0) && (
        <details className="lz-fold" open={a.introduced.length > 0}>
          <summary>
            <Icon name={a.introduced.length ? "tri" : "check"} />
            {tr("Conflictos: ", "Conflicts: ")}{a.resolved.length}{tr(" resuelve · ", " resolves · ")}{a.introduced.length}{tr(" introduce · ", " introduces · ")}{a.remaining.length}{tr(" siguen", " remain")}
          </summary>
          <div className="in">
            <ul className="lz-cl">
              {a.resolved.map((c, i) => (
                <li key={`r${i}`} className="ok">{tr("Resuelve: ", "Resolves: ")}{c.message}</li>
              ))}
              {a.introduced.map((c, i) => (
                <li key={`i${i}`}>{tr("Introduce: ", "Introduces: ")}{c.message} {c.hint}</li>
              ))}
              {a.remaining.map((c, i) => (
                <li key={`s${i}`}>{tr("Sigue: ", "Remains: ")}{c.message}</li>
              ))}
            </ul>
          </div>
        </details>
      )}
      {a.overridden.length > 0 && (
        <p className="lz-hint">{tr("La política gana en ", "The policy wins in ")}{a.overridden.length}{tr(" valor(es): esos cambios no tendrán efecto.", " value(s): those changes will have no effect.")}</p>
      )}
      {a.hypothetical && <p className="lz-hint">{tr("Este perfil no está activo: el análisis supone que lo activarías.", "This profile is not active: the analysis assumes you would activate it.")}</p>}
    </>
  );

  return (
    <div style={{ marginTop: 10 }}>
      {narrow && decisionBlock}
      {changes.length > 0 && (
        <ul className="lz-changes">
          {changes.map((c, i) => (
            <li key={c.text}>
              <div className="row">
                <span className="lz-pn">P{i + 1}</span>
                <span className="grow">
                  {OP_TEXT[c.op]} {c.text}
                </span>
                {(() => {
                  const id = changeNode(c.text);
                  const open = id && c.op !== "added" ? openPiece(id) : null;
                  return open ? (
                    <button type="button" className="lz-link" onClick={open}>
                      {tr("Abrir", "Open")}
                    </button>
                  ) : null;
                })()}
              </div>
            </li>
          ))}
        </ul>
      )}
      {analysisBlock}
      {message.analysisError && <p className="lz-hint">{tr("No se pudo analizar la propuesta: ", "Could not analyze the proposal: ")}{message.analysisError}</p>}
      <details className="lz-fold">
        <summary>{tr("Ver el cambio en el perfil (TOML · ", "View the change in the profile (TOML · ")}{p.diff.filter((l) => l.kind !== "same").length}{tr(" líneas)", " lines)")}</summary>
        <div className="in">
          <DiffView lines={p.diff} />
        </div>
      </details>
      {!narrow && decisionBlock}
      {valid && (
        <div className="lz-a-actions" style={{ marginTop: 12 }}>
          {confirming ? (
            <>
              <button type="button" className="lz-btn primary" autoFocus onClick={onSave}>
                {tr("Reemplazar el perfil guardado", "Replace the saved profile")}
              </button>
              <button type="button" className="lz-btn line" onClick={onCancelConfirm}>
                {tr("Cancelar", "Cancel")}
              </button>
            </>
          ) : (
            <button type="button" className="lz-btn primary" disabled={needsDecision} aria-describedby={needsDecision ? reasonId : undefined} onClick={onConfirm}>
              {tr("Guardar en el perfil", "Save to the profile")}
            </button>
          )}
          {a && a.files.length > 0 && (
            <button type="button" className="lz-link" onClick={onFiles}>
              {tr("Ver en archivos (", "View in files (")}{a.files.length})
            </button>
          )}
          <button type="button" className="lz-link" onClick={onAdjust}>
            {tr("Ajustar en el editor", "Adjust in the editor")}
          </button>
          <button type="button" className="lz-link muted" onClick={onDiscard}>
            {tr("Descartar", "Discard")}
          </button>
        </div>
      )}
    </div>
  );
}

const KIND_TEXT: Record<PieceKind, string> = { skill: tr("la skill", "the skill"), agent: tr("el subagente", "the subagent"), mcp: tr("el MCP", "the MCP"), hook: tr("el hook", "the hook"), instructions: tr("las instrucciones", "the instructions") };

/** Objetivos sugeridos al conectar, según el tipo de pieza (deterministas, no del agente). */
function suggestions(kind: PieceKind, name: string, agent: string | null): string[] {
  if (agent === null) {
    return kind === "agent"
      ? [tr(`Que el orquestador delegue en ${name} lo que le corresponde y valide su respuesta`, `Have the orchestrator delegate to ${name} what belongs to it and validate its answer`), tr(`Que ${name} se use solo cuando la tarea lo pida explícitamente`, `Have ${name} used only when the task explicitly asks for it`)]
      : [tr(`Que el orquestador use ${name} cuando la tarea lo pida`, `Have the orchestrator use ${name} when the task calls for it`)];
  }
  switch (kind) {
    case "mcp":
      return [tr(`Que ${agent} use ${name} solo para su tarea`, `Have ${agent} use ${name} only for its task`), tr(`Que ${agent} consulte ${name} antes de proponer cambios`, `Have ${agent} consult ${name} before proposing changes`)];
    case "skill":
      return [tr(`Que ${agent} siga el procedimiento de ${name} en su trabajo`, `Have ${agent} follow the ${name} procedure in its work`), tr(`Que ${agent} la use solo cuando la tarea lo pida`, `Have ${agent} use it only when the task calls for it`)];
    case "agent":
      return [tr(`Que ${agent} delegue en ${name} la parte que le corresponde y valide su respuesta`, `Have ${agent} delegate to ${name} the part that belongs to it and validate its answer`), tr(`Que ${agent} pase a ${name} la verificación final`, `Have ${agent} hand the final check to ${name}`)];
    default:
      return [tr(`Que ${name} se ejecute solo durante el trabajo de ${agent}`, `Have ${name} run only while ${agent} is working`)];
  }
}

/** Texto de un duplicado para la persona (spec 19, «Piezas en las dos capas»). */
function overlapText(o: Overlap, kind: PieceKind, name: string, corporateName: string): string {
  const what = KIND_TEXT[kind];
  if (o.other === "corporate") {
    return o.sameness === "identical"
      ? tr(`La política ya tiene ${what} ${name}, igual. Añadirlo aquí no cambia nada mientras ese corporativo esté activo; solo sirve para cuando no lo esté.`, `The policy already has ${what} ${name}, identical. Adding it here changes nothing while that corporate profile is active; it only matters when it is not.`)
      : o.sameness === "different"
        ? tr(`La política ya tiene ${what} ${name} con otro contenido. Mientras ese corporativo esté activo se usa el suyo y este se ignora.`, `The policy already has ${what} ${name} with different content. While that corporate profile is active, its version is used and this one is ignored.`)
        : tr(`La política tiene ${o.name}, que hace lo mismo. Los clientes verían los dos.`, `The policy has ${o.name}, which does the same thing. The clients would see both.`);
  }
  const where = o.profiles.map((p) => tr(`«${p.name}»`, `“${p.name}”`)).join(", ");
  if (o.sameness === "similar") return tr(`En ${where} está ${o.name}, que hace lo mismo con otro nombre. Los clientes verían los dos.`, `${where} has ${o.name}, which does the same thing under another name. The clients would see both.`);
  if (kind === "instructions") return tr(`En ${where} ya están estas instrucciones. Las de las dos capas se juntan, así que el texto llegaría dos veces.`, `${where} already has these instructions. Both layers are combined, so the text would arrive twice.`);
  return o.sameness === "identical"
    ? tr(`En ${where} ya está ${what} ${name}, igual. A los clientes llega una sola vez (la de ${corporateName}), pero queda duplicado en Reins.`, `${where} already has ${what} ${name}, identical. The clients get it only once (the one from ${corporateName}), but it stays duplicated in Reins.`)
    : tr(`En ${where} está ${what} ${name} con otro contenido. Mientras ${corporateName} esté activo gana su versión y la personal se ignora.`, `${where} has ${what} ${name} with different content. While ${corporateName} is active, its version wins and the personal one is ignored.`);
}

/** Diálogo de conexión (spec 19, «Cuándo pregunta y cuándo no»; propuesta C9): objetivo,
 * exclusivo o compartido con recomendación, lo que Codex no puede imponer y qué hacer si la
 * pieza ya está en la otra capa. */
function ConnectCard({
  request,
  target,
  targetName,
  canAsk,
  onAsk,
  onDirect,
  onCancel,
}: {
  request: NonNullable<AskRequest["connect"]>;
  target: string;
  targetName: string;
  canAsk: boolean;
  onAsk: (message: string, removals: Removal[]) => void;
  onDirect: (exclusive: boolean, codex: "global" | "skip" | null, removals: Removal[]) => void;
  onCancel: () => void;
}) {
  const { kind, name, agent, corporate } = request;
  const toMain = agent === null;
  const isDelegation = kind === "agent";
  const policy = target === POLICY_ID;
  // Recomendación por reglas: MCP y hooks exclusivos (se imponen en Claude Code); las skills
  // compartidas (ningún cliente puede ocultarlas).
  const recommendedExclusive = kind === "mcp" || kind === "hook";
  const [goal, setGoal] = useState("");
  const [exclusive, setExclusive] = useState(recommendedExclusive);
  const [codex, setCodex] = useState<"global" | "skip">("skip");
  const [overlaps, setOverlaps] = useState<Overlap[] | null>(null);
  // Perfiles de los que se quita cada duplicado: clave `nombre|perfil`.
  const [remove, setRemove] = useState<Set<string>>(new Set());

  useEffect(() => {
    let live = true;
    api
      .pieceOverlap(target, kind, name, corporate)
      .then((list) => {
        if (!live) return;
        setOverlaps(list);
        // Recomendación: quitar del perfil activo lo idéntico (o las instrucciones, que sí se
        // duplican) si nada depende de ello; mantener lo distinto.
        const pick = new Set<string>();
        for (const o of list) {
          const recommended = o.sameness === "identical" || kind === "instructions";
          for (const p of o.profiles) if (recommended && p.active && p.dependents.length === 0) pick.add(`${o.name}|${p.id}`);
        }
        setRemove(pick);
      })
      .catch(() => live && setOverlaps([]));
    return () => {
      live = false;
    };
  }, [target, kind, name, corporate]);

  const chosen: Removal[] = (overlaps ?? []).flatMap((o) => o.profiles.filter((p) => remove.has(`${o.name}|${p.id}`)).map((p) => ({ id: p.id, profile: p.name, kind, name: o.name })));
  const toggle = (key: string) =>
    setRemove((set) => {
      const next = new Set(set);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const scope = exclusive ? tr(`solo para ${agent}`, `only for ${agent}`) : tr("compartido con todos", "shared with everyone");
  const removalNote = chosen.length > 0 ? tr(` La persona decidió quitar de su perfil personal: ${chosen.map((r) => `«${r.name}» de «${r.profile}»`).join(", ")}; no lo cuentes como parte de esa capa.`, ` The person decided to remove from their personal profile: ${chosen.map((r) => `“${r.name}” from “${r.profile}”`).join(", ")}; do not count it as part of that layer.`) : "";
  const layerText = policy ? tr(`la política corporativa «${targetName}»`, `the corporate policy “${targetName}”`) : tr(`el perfil «${targetName}»`, `the profile “${targetName}”`);
  const goalText = goal.trim() || tr("(sin indicar)", "(not specified)");
  const message = toMain
    ? tr(`[Añadir ${KIND_TEXT[kind]} «${name}» al agente principal de ${layerText}] Objetivo: ${goalText}. Conéctalo en la composición. Propón cuándo debe delegar el orquestador en él (su descripción), su contrato (qué recibe y qué devuelve) y el cambio en las instrucciones del orquestador de esta capa; si esta capa no tiene instrucciones, crea un bloque nuevo en su catálogo y conéctalo.${removalNote}`, `[Add ${KIND_TEXT[kind]} “${name}” to the main agent of ${layerText}] Goal: ${goalText}. Connect it in the composition. Propose when the orchestrator should delegate to it (its description), its contract (what it receives and returns) and the change to this layer's orchestrator instructions; if this layer has no instructions, create a new block in its catalog and connect it.${removalNote}`)
    : isDelegation
      ? tr(`[Delegación: ${agent} → ${name}, en ${layerText}] Objetivo: ${goalText}. Conecta la delegación en la composición y ajusta los contratos de ambos y el bloque de delegación del orquestador si hace falta.${removalNote}`, `[Delegation: ${agent} → ${name}, in ${layerText}] Goal: ${goalText}. Connect the delegation in the composition and adjust both contracts and the orchestrator's delegation block if needed.${removalNote}`)
      : tr(`[Conectar ${kind} «${name}» a «${agent}», ${scope}${kind === "mcp" && exclusive ? `; en Codex: ${codex === "global" ? "instalar para todos" : "no instalar"}` : ""}, en ${layerText}] Objetivo: ${goalText}. Conéctalo en la composición y ajusta la pieza de ${agent} (instrucciones y contrato) para ese objetivo.${removalNote}`, `[Connect ${kind} “${name}” to “${agent}”, ${scope}${kind === "mcp" && exclusive ? `; in Codex: ${codex === "global" ? "install for everyone" : "do not install"}` : ""}, in ${layerText}] Goal: ${goalText}. Connect it in the composition and adjust the ${agent} piece (instructions and contract) for that goal.${removalNote}`);

  const title = toMain ? tr(`Añadir ${KIND_TEXT[kind]} ${name} al agente principal`, `Add ${KIND_TEXT[kind]} ${name} to the main agent`) : isDelegation ? tr(`Que ${agent} delegue en ${name}`, `Have ${agent} delegate to ${name}`) : tr(`Conectar ${KIND_TEXT[kind]} ${name} a ${agent}`, `Connect ${KIND_TEXT[kind]} ${name} to ${agent}`);
  const question = toMain
    ? isDelegation
      ? tr(`¿Para qué quieres ${name} en ${policy ? "la política" : "este perfil"}?`, `What do you want ${name} for in ${policy ? "the policy" : "this profile"}?`)
      : tr(`¿Qué quieres que haga el orquestador con ${name}?`, `What should the orchestrator do with ${name}?`)
    : isDelegation
      ? tr(`¿Qué debe delegar ${agent} en ${name}?`, `What should ${agent} delegate to ${name}?`)
      : tr(`¿Qué quieres que haga ${agent} con ${name}?`, `What should ${agent} do with ${name}?`);

  return (
    <div className="lz-connect" role="group" aria-labelledby="lz-connect-title">
      <h3 id="lz-connect-title">{title}</h3>
      {overlaps && overlaps.length > 0 && (
        <div className="lz-note warn lz-overlap" role="status">
          <Icon name="tri" />
          <div className="grow">
            {overlaps.map((o) => (
              <div key={o.name + o.sameness}>
                <p style={{ margin: "0 0 6px" }}>{overlapText(o, kind, name, policy ? targetName : tr("el corporativo", "the corporate profile"))}</p>
                {o.profiles.map((p) => {
                  const key = `${o.name}|${p.id}`;
                  return (
                    <label key={key} className="lz-check">
                      <input type="checkbox" checked={remove.has(key)} onChange={() => toggle(key)} />
                      {tr("Quitar ", "Remove ")}{o.name}{tr(" de «", " from “")}{p.name}{tr("»", "”")}{p.active ? tr(" (activo)", " (active)") : ""}
                      {p.dependents.length > 0 && <span className="lz-muted"> · {p.dependents.join("; ")}</span>}
                    </label>
                  );
                })}
                {o.profiles.length > 0 && (
                  <p className="lz-hint" style={{ margin: "4px 0 0" }}>
                    {o.profiles.some((p) => p.dependents.length > 0)
                      ? tr("Algo depende de él en tu perfil: se recomienda mantenerlo. Si lo quitas, las delegaciones hacia él se conservan mientras el corporativo lo aporte.", "Something in your profile depends on it: we recommend keeping it. If you remove it, the delegations to it are kept while the corporate profile provides it.")
                      : tr("Si lo quitas y después desactivas el corporativo, dejarás de tenerlo. Se quita al guardar; el catálogo no se toca.", "If you remove it and later turn off the corporate profile, you will no longer have it. It is removed when you save; the catalog is not touched.")}
                  </p>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
      <div className="lz-form">
        <label htmlFor="lz-connect-goal">{question}</label>
        <textarea id="lz-connect-goal" rows={2} value={goal} onChange={(e) => setGoal(e.target.value)} />
      </div>
      <div className="chips">
        {suggestions(kind, name, agent).map((t) => (
          <button key={t} type="button" className="lz-example" onClick={() => setGoal(t)}>
            {t}
          </button>
        ))}
      </div>
      {!toMain && !isDelegation && kind !== "instructions" && (
        <div className="lz-radios" role="radiogroup" aria-label={tr("Alcance", "Scope")}>
          <label>
            <input type="radio" name="lz-connect-scope" checked={exclusive} onChange={() => setExclusive(true)} />
            {tr("Solo para ", "Only for ")}{agent}
            {recommendedExclusive && tr(" (recomendado)", " (recommended)")}
          </label>
          <label>
            <input type="radio" name="lz-connect-scope" checked={!exclusive} onChange={() => setExclusive(false)} />
            {tr("Compartido con todos", "Shared with everyone")}
            {!recommendedExclusive && tr(" (recomendado)", " (recommended)")}
          </label>
        </div>
      )}
      {!toMain && !isDelegation && exclusive && (
        <p className="lz-hint" style={{ margin: 0 }}>
          {kind === "skill"
            ? tr("Ningún cliente permite ocultar una skill: se precarga en el subagente y los demás también la ven; en Codex, los otros roles la desactivan.", "No client can hide a skill: it is preloaded in the subagent and the others see it too; in Codex, the other roles turn it off.")
            : kind === "mcp"
              ? tr("En Claude Code queda solo en el archivo del subagente. Codex no admite MCP por subagente:", "In Claude Code it stays only in the subagent's file. Codex does not support MCP per subagent:")
              : tr("En Claude Code queda solo en el archivo del subagente. Codex no admite hooks por subagente: no se instala en Codex.", "In Claude Code it stays only in the subagent's file. Codex does not support hooks per subagent: it is not installed in Codex.")}
        </p>
      )}
      {!toMain && kind === "mcp" && exclusive && (
        <div className="lz-radios" role="radiogroup" aria-label={tr("En Codex", "In Codex")}>
          <label>
            <input type="radio" name="lz-connect-codex" checked={codex === "skip"} onChange={() => setCodex("skip")} />
            {tr("En Codex, no instalarlo (recomendado)", "In Codex, do not install it (recommended)")}
          </label>
          <label>
            <input type="radio" name="lz-connect-codex" checked={codex === "global"} onChange={() => setCodex("global")} />
            {tr("En Codex, instalarlo para todos", "In Codex, install it for everyone")}
          </label>
        </div>
      )}
      <div className="lz-a-actions">
        <button type="button" className="lz-btn primary" disabled={!canAsk || overlaps === null} onClick={() => onAsk(message, chosen)}>
          {tr("Proponer con el asistente", "Propose with the assistant")}
        </button>
        <button type="button" className="lz-link" disabled={overlaps === null} onClick={() => onDirect(toMain || isDelegation ? false : exclusive, !toMain && kind === "mcp" && exclusive ? codex : null, chosen)}>
          {tr("Conectar sin asistente", "Connect without the assistant")}
        </button>
        <button type="button" className="lz-link muted" onClick={onCancel}>
          {tr("Cancelar", "Cancel")}
        </button>
      </div>
    </div>
  );
}

const AREA_TEXT: Record<FileArea, string> = { skill: "Skill", agent: tr("Subagente", "Subagent"), instructions: tr("Instrucciones", "Instructions"), hook_script: tr("Script de hook", "Hook script"), mcp: "MCP", hook: "Hook" };

/** Archivos fuera del perfil y acciones de Reins propuestos: diferencia por archivo, lista de
 * acciones y guardado confirmado (o automático si la persona desactivó esa garantía). */
function ChangesCard({
  files,
  actions,
  state,
  report,
  autoSaved,
  confirming,
  onConfirm,
  onCancelConfirm,
  onSave,
  onDiscard,
  onReview,
  pendingChanges,
}: {
  files: FileProposal[];
  actions: ProposedAction[];
  state: ProposalState;
  report?: AssistantSaveReport;
  autoSaved: boolean;
  confirming: boolean;
  onConfirm: () => void;
  onCancelConfirm: () => void;
  onSave: () => void;
  onDiscard: () => void;
  onReview: () => void;
  pendingChanges: number;
}) {
  const changed = files.reduce((n, f) => n + f.changes.length, 0);
  const problems = [
    ...files.flatMap((f) => f.problems.map((p) => `${f.target}: ${p}`)),
    ...actions.flatMap((a) => a.problems.map((p) => `${a.summary}: ${p}`)),
  ];
  const what = [changed > 0 ? count(changed, tr("archivo", "file"), tr("archivos", "files")) : "", actions.length > 0 ? count(actions.length, tr("acción", "action"), tr("acciones", "actions")) : ""].filter(Boolean).join(tr(" y ", " and "));

  if (state === "discarded") return <p className="lz-hint">{tr("Cambios descartados.", "Changes discarded.")}</p>;
  if (state === "saved")
    return (
      <div className={report?.failed ? "lz-note err" : "lz-note ok plain"}>
        <Icon name={report?.failed ? "error" : "check"} />
        <div className="grow">
          {autoSaved ? tr("Guardado sin confirmación (garantía desactivada).", "Saved without confirmation (safeguard turned off).") : tr("Guardado.", "Saved.")}
          {report && report.files > 0 && tr(` ${count(report.files, "archivo escrito", "archivos escritos")}.`, ` ${count(report.files, "file", "files")} written.`)}
          {report?.backup && (
            <>
              {" "}{tr("El contenido anterior está en ", "The previous content is in ")}<span className="lz-mono">{report.backup}</span>.
            </>
          )}
          {report?.policy_archived && tr(" Se archivó una versión de la política en su historial.", " A version of the policy was archived in its history.")}
          {report && report.done.length > 0 && (
            <ul className="lz-cl">
              {report.done.map((d) => (
                <li key={d} className="ok">
                  {d}
                </li>
              ))}
            </ul>
          )}
          {report?.failed && <p>{tr("Falló: ", "Failed: ")}{report.failed}{tr(". Las acciones siguientes no se hicieron.", ". The actions after it were not done.")}</p>}
          {report?.done.some((d) => /^(Aplicado|Applied)/.test(d)) ? (
            report.applied_backup && (
              <p className="lz-hint" style={{ margin: "6px 0 0" }}>
                {tr("Aplicado con respaldo ", "Applied with backup ")}<span className="lz-mono">{report.applied_backup}</span>{tr(": se puede deshacer en «Historial».", ": you can undo it in “History”.")}
              </p>
            )
          ) : pendingChanges > 0 ? (
            <p className="lz-hint" style={{ margin: "6px 0 0" }}>{tr("Nada llega a Claude Code ni a Codex hasta que apliques en «Cambios».", "Nothing reaches Claude Code or Codex until you apply it in “Changes”.")}</p>
          ) : (
            <p className="lz-hint" style={{ margin: "6px 0 0" }}>{tr("Ya está aplicado en Claude Code y Codex.", "It is already applied in Claude Code and Codex.")}</p>
          )}
          {pendingChanges > 0 && (
            <div className="lz-actions" style={{ marginTop: 6 }}>
              <button type="button" className="lz-btn primary" onClick={onReview}>
                {tr("Revisar y aplicar", "Review and apply")}
              </button>
            </div>
          )}
        </div>
      </div>
    );

  return (
    <div style={{ marginTop: 10 }}>
      {files.map((f) =>
        f.changes.map((c) => (
          <details key={`${f.area}/${f.target}/${c.path}`} className="lz-fold" open={changed === 1}>
            <summary>
              <Icon name={f.warnings.length ? "tri" : "ring"} />
              {AREA_TEXT[f.area]} {f.target}
              {f.area === "skill" ? `/${c.path}` : ""} · {c.diff.filter((l) => l.kind !== "same").length}{tr(" líneas", " lines")}
              <span className="lz-hint"> · {f.location}</span>
            </summary>
            <div className="in">
              {f.warnings.map((w) => (
                <p key={w} className="lz-hint" style={{ marginTop: 0 }}>
                  {w}
                </p>
              ))}
              <DiffView lines={c.diff} />
            </div>
          </details>
        )),
      )}
      {actions.length > 0 && (
        <ul className="lz-changes">
          {actions.map((a, i) => (
            <li key={`${i}-${a.summary}`}>
              <div className="row">
                <span className="lz-pn">A{i + 1}</span>
                <span className="grow">{a.summary}</span>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div className="lz-a-actions" style={{ marginTop: 12 }}>
        {problems.length === 0 &&
          (confirming ? (
            <>
              <button type="button" className="lz-btn primary" autoFocus onClick={onSave}>
                {tr("Confirmar: ", "Confirm: ")}{what}
              </button>
              <button type="button" className="lz-btn line" onClick={onCancelConfirm}>
                {tr("Cancelar", "Cancel")}
              </button>
            </>
          ) : (
            <button type="button" className="lz-btn primary" onClick={onConfirm}>
              {tr("Guardar cambios", "Save changes")}
            </button>
          ))}
        <button type="button" className="lz-link muted" onClick={onDiscard}>
          {tr("Descartar", "Discard")}
        </button>
      </div>
    </div>
  );
}

/** Barra flotante del asistente: abre el panel y enseña su estado sin ocupar sitio. */
export function AssistantBar({
  phase,
  agent,
  startedAt,
  scope,
  room,
  center,
  onOpen,
  away,
}: {
  phase: AssistantPhase;
  agent: Provider | null;
  startedAt: number | null;
  scope: "profile" | "policy";
  /** Ancho disponible entre los controles de zoom; por debajo de 360 px se compacta. */
  room: number;
  /** Con un panel a la derecha: centro (px) del hueco libre; la barra va compacta ahí. */
  center?: number;
  onOpen: () => void;
  away: boolean;
}) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (phase !== "running") return;
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, [phase]);
  const name = agent ? providerName[agent] : tr("el agente", "the agent");
  return (
    <button
      type="button"
      className={["lz-abar", away ? "away" : "", room < 360 || center !== undefined ? "compact" : ""].filter(Boolean).join(" ")}
      style={center !== undefined ? { left: center } : Number.isFinite(room) && room >= 360 ? { maxWidth: room } : undefined}
      onClick={onOpen}
      aria-label={tr("Abrir el asistente (⌘K)", "Open the assistant (⌘K)")}
      tabIndex={away ? -1 : 0}
    >
      <span className="txt">
        {phase === "running" ? (
          <>
            <b>{tr("Esperando a ", "Waiting for ")}{name}</b> · {Math.max(0, Math.floor((now - (startedAt ?? now)) / 1000))} s
          </>
        ) : phase === "proposal" ? (
          <>
            <b>{tr("Propuesta sin guardar", "Unsaved proposal")}</b>{tr(" · ábrela para revisarla", " · open it to review")}
          </>
        ) : phase === "error" ? (
          <>
            <b>{tr("El asistente no respondió", "The assistant did not answer")}</b>{tr(" · ábrelo para reintentar", " · open it to try again")}
          </>
        ) : scope === "policy" ? (
          tr("Pide un cambio en la política o pregunta…", "Ask for a change to the policy or ask a question…")
        ) : (
          tr("Pide un cambio o pregunta…", "Ask for a change or ask a question…")
        )}
      </span>
      <span className="short">{tr("Asistente", "Assistant")}</span>
      <kbd>⌘K</kbd>
    </button>
  );
}
