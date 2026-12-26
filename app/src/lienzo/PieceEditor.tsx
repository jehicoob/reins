// Vista de una pieza con archivo (subagente, skill, MCP, hook o bloque de instrucciones): una
// sola fuente por pieza (docs/spec/20-vista-pieza.md). El archivo es la verdad; los campos son
// su cabecera y se sincronizan en los dos sentidos **a través del núcleo** (`piece_fields`,
// `patch_piece_text`, `set_piece_body`): la interfaz nunca serializa YAML ni TOML.
//
// Guardar es explícito («Guardar» o ⌘S) y escribe solo esta pieza con `save_piece`, que se
// niega si el archivo cambió desde que se leyó («Cambió mientras editabas»). Lo de «En este
// perfil» (clientes de destino y modelo que sustituye) se guarda después con `edit_composition`.

import { useCallback, useEffect, useId, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, errorText } from "../api";
import { Tabs } from "../components";
import { EFFORT_LABEL } from "../pickers";
import type { CompositionEdit, Effort, FieldsReport, Op, PieceDoc, PieceFile, PieceKind, Provider } from "../types";
import { Markdown } from "../views/LazyMarkdown";
import { Code, compact, lineDiff } from "./Code";
import { CodeEditor } from "./CodeEditor";
import { hookCompanions, nodeForOp } from "./graph";
import { Icon } from "./Icon";
import type { GraphNode } from "./graph";
import type { MenuItem } from "./Menus";
import {
  client,
  ExitConfirm,
  layerName,
  MarkNotes,
  OriginBlock,
  originText,
  PieceHead,
  ProbeBlock,
  Row,
  useInstructionBlocks,
} from "./pieceParts";
import { Elapsed, tildePath } from "../components";
import type { PieceEnv, PieceIncoming } from "./pieceParts";
import { entryState, entryView, usePieceFiles } from "./usePieceFiles";
import { tr } from "../i18n";

const PROVIDERS: Provider[] = ["claude", "codex"];
const KIND_NAME: Record<PieceKind, string> = { agent: tr("Subagente", "Subagent"), skill: "Skill", mcp: "MCP", hook: "Hook", instructions: tr("Bloque de instrucciones", "Instruction block") };
const EFFORTS: Effort[] = ["low", "medium", "high", "xhigh", "max"];
const EVENTS = [
  "SessionStart", "SessionEnd", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest",
  "Notification", "SubagentStart", "SubagentStop", "Stop", "PreCompact", "PostCompact", "PreModelRequest", "PostModelRequest", "Interrupt",
];

/** Claves de cabecera que la vista sabe editar, por tipo y archivo. */
function knownKeys(kind: PieceKind, file: PieceFile | null): string[] {
  if (!file) return [];
  if (kind === "agent") {
    if (file.id === "agent") return ["description", "instructions", "models", "contract"];
    if (file.id === "codex") return ["name", "description", "model", "model_reasoning_effort", "developer_instructions"];
    return ["name", "description", "model", "effort"];
  }
  if (kind === "skill") return ["name", "description"];
  if (kind === "mcp") return ["type", "url", "command", "args", "bearer_env", "env_vars"];
  if (kind === "hook") return ["event", "matcher", "timeout", "command"];
  return [];
}

/** Clave del modelo y del esfuerzo de un cliente en un archivo de subagente. */
function modelKeys(file: PieceFile, p: Provider): { model: string; effort: string } {
  if (file.id === "agent") return { model: `models.${p}.model`, effort: `models.${p}.effort` };
  if (file.id === "codex") return { model: "model", effort: "model_reasoning_effort" };
  return { model: "model", effort: "effort" };
}

/** Nombre en la interfaz de las claves que se enseñan en solo lectura. */
const KEY_LABEL: Record<string, string> = {
  model: tr("Modelo", "Model"),
  effort: tr("Esfuerzo", "Effort"),
  model_reasoning_effort: tr("Esfuerzo", "Effort"),
  type: tr("Transporte", "Transport"),
  url: "URL",
  command: tr("Orden", "Command"),
  args: tr("Argumentos", "Arguments"),
  bearer_env: tr("Credencial", "Credential"),
  env_vars: "Variables",
  event: tr("Evento", "Event"),
  matcher: tr("Filtro", "Filter"),
  timeout: tr("Tiempo máximo", "Timeout"),
};

const asText = (v: unknown): string => (v === undefined || v === null ? "" : Array.isArray(v) ? v.join(", ") : String(v));
const baseName = (path: string) => path.split("/").pop() ?? path;

/** Un campo con etiqueta, ayuda y error enlazados (`aria-describedby`). */
function Field({ label, wide, hint, error, children }: { label: string; wide?: boolean; hint?: ReactNode; error?: string | null; children: (id: string, describedBy: string | undefined) => ReactNode }) {
  const id = useId();
  const noteId = `${id}-note`;
  return (
    <div className={wide ? "f wide" : "f"}>
      <label htmlFor={id}>{label}</label>
      {children(id, error || hint ? noteId : undefined)}
      {error ? (
        <small id={noteId} className="lz-ferr">
          {error}
        </small>
      ) : hint ? (
        <small id={noteId} className="lz-hint lz-fhint">
          {hint}
        </small>
      ) : null}
    </div>
  );
}

interface Props {
  env: PieceEnv;
  /** Nodo del lienzo (no lo hay para un bloque de instrucciones). */
  node: GraphNode | null;
  kind: PieceKind;
  name: string;
  initialTab?: string;
  incoming?: PieceIncoming;
}

type SaveState = { phase: "idle" } | { phase: "saving"; since: number } | { phase: "error"; message: string };

export function PieceEditor({ env, node, kind, name, initialTab, incoming }: Props) {
  const { status, model, target } = env;
  const title = useRef<HTMLHeadingElement>(null);
  const [reload, setReload] = useState(0);
  const [doc, setDoc] = useState<PieceDoc | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadingSince] = useState(Date.now());
  const [texts, setTextsState] = useState<Record<string, string>>({});
  const textsRef = useRef<Record<string, string>>({});
  const [fields, setFields] = useState<Record<string, FieldsReport>>({});
  const [bodies, setBodies] = useState<Record<string, string>>({});
  const [pending, setPending] = useState<Set<string>>(new Set());
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [active, setActive] = useState<string | null>(null);
  const [fullText, setFullText] = useState(false);
  const [preview, setPreview] = useState(false);
  const [diffOn, setDiffOn] = useState(false);
  // Ventana baja: los campos de la cabecera se pliegan para dejar el editor a la vista.
  const [short, setShort] = useState(() => window.innerHeight < 640);
  useEffect(() => {
    const onResize = () => setShort(window.innerHeight < 640);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  const [extra, setExtra] = useState<string | null>(null);
  const [tab, setTab] = useState<string>(initialTab ?? "file");
  const [providersEdit, setProvidersEdit] = useState<Provider[] | null | undefined>(undefined);
  const [modelEdits, setModelEdits] = useState<Partial<Record<Provider, string | null>>>({});
  const [save, setSave] = useState<SaveState>({ phase: "idle" });
  const [changed, setChanged] = useState<{ ids: string[]; theirs: PieceDoc | null } | null>(null);
  const [savedPending, setSavedPending] = useState(false);
  // Guardado de archivos que los clientes ya usan desde el catálogo: activo sin aplicar.
  const [savedLive, setSavedLive] = useState(false);
  const [saveWarnings, setSaveWarnings] = useState<string[]>([]);
  const [announce, setAnnounce] = useState("");
  const [origin, setOrigin] = useState(false);
  const [askRemove, setAskRemove] = useState(false);
  const [contractOpen, setContractOpen] = useState(false);
  const [incomingNote, setIncomingNote] = useState<string | null>(null);
  const [suggested, setSuggested] = useState<Partial<Record<Provider, string[]>>>({});
  const timers = useRef<Record<string, { t: number; run: () => void }>>({});
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  const errId = useId();

  const setText = useCallback((id: string, text: string) => {
    textsRef.current = { ...textsRef.current, [id]: text };
    setTextsState(textsRef.current);
  }, []);
  const enqueue = useCallback(<T,>(op: () => Promise<T>) => {
    const next = chain.current.then(op, op);
    chain.current = next.catch(() => undefined);
    return next;
  }, []);

  useEffect(() => {
    api.suggestedModels().then(setSuggested).catch(() => setSuggested({}));
  }, []);

  // ---------- lectura
  useEffect(() => {
    let cancelled = false;
    setLoadError(null);
    api
      .readPiece(target, kind, name)
      .then(async (d) => {
        const reports: Record<string, FieldsReport> = {};
        await Promise.all(
          d.files
            .filter((f) => f.format === "frontmatter" || f.format === "toml")
            .map(async (f) => {
              reports[f.id] = await api.pieceFields(f.format, f.body_key, f.text).catch(() => ({ values: {}, body: f.text, error: null }));
            }),
        );
        if (cancelled) return;
        textsRef.current = Object.fromEntries(d.files.map((f) => [f.id, f.text]));
        setTextsState(textsRef.current);
        setFields(reports);
        setBodies(Object.fromEntries(Object.entries(reports).map(([id, r]) => [id, r.body])));
        setPending(new Set());
        setFieldErrors({});
        setChanged(null);
        setDiffOn(false);
        setDoc(d);
        setActive((a) => {
          if (a && d.files.some((f) => f.id === a)) return a;
          const ids = d.files.map((f) => f.id);
          if (kind === "agent") return (env.filter === "codex" && ids.includes("codex") ? "codex" : ["claude", "codex", "agent"].find((i) => ids.includes(i))) ?? ids[0] ?? null;
          return ids[0] ?? null;
        });
      })
      .catch((err) => !cancelled && setLoadError(errorText(err)));
    return () => {
      cancelled = true;
    };
    // `env.filter` solo elige el archivo inicial.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target, kind, name, reload]);

  // Foco al título al abrir y al cambiar de pieza (§12).
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
  }, [kind, name]);

  // ---------- archivos
  const files = doc?.files ?? [];
  const byId = (id: string | null) => files.find((f) => f.id === id) ?? null;
  const agentFiles = files.filter((f) => ["claude", "codex", "agent"].includes(f.id));
  const fieldsFile =
    kind === "agent" ? byId(active) : kind === "skill" ? byId("skill") ?? files[0] ?? null : kind === "mcp" ? byId("mcp") ?? files[0] ?? null : kind === "hook" ? byId("hook") ?? files[0] ?? null : null;
  const hasBody = (f: PieceFile | null) => !!f && (f.format === "frontmatter" || (f.format === "toml" && !!f.body_key));
  const editorFile: PieceFile | null =
    kind === "instructions"
      ? byId("instructions") ?? files[0] ?? null
      : fullText
        ? fieldsFile
        : kind === "hook"
          ? byId("script")
          : hasBody(fieldsFile)
            ? fieldsFile
            : null;
  const bodyMode = !!editorFile && editorFile === fieldsFile && !fullText && hasBody(editorFile);
  const extras = kind === "skill" ? files.filter((f) => f.id !== "skill") : [];
  const editable = !!doc?.editable;
  const report = fieldsFile ? fields[fieldsFile.id] : undefined;
  const values = report?.values ?? {};
  const headerBroken = !!report?.error;
  const usage = doc?.usage ?? null;
  const agentData = node?.data.kind === "agent" ? node.data.agent : null;

  // ---------- sincronía campos ↔ texto (siempre por el núcleo)
  const markPending = (id: string, on: boolean) =>
    setPending((s) => {
      const n = new Set(s);
      if (on) n.add(id);
      else n.delete(id);
      return n;
    });
  const schedule = (id: string, run: () => Promise<void>) => {
    const old = timers.current[id];
    if (old) window.clearTimeout(old.t);
    markPending(id, true);
    const go = () => {
      delete timers.current[id];
      void enqueue(run).finally(() => markPending(id, false));
    };
    timers.current[id] = { t: window.setTimeout(go, 300), run: go };
  };
  /** Ejecuta ya lo que esperaba los 300 ms y espera a que el núcleo responda. */
  const flush = async () => {
    for (const { t, run } of Object.values(timers.current)) {
      window.clearTimeout(t);
      run();
    }
    await chain.current;
  };

  const applyField = (file: PieceFile, key: string, value: unknown) => {
    setFields((f) => {
      const cur = f[file.id] ?? { values: {}, body: "", error: null };
      const nextValues = { ...cur.values };
      if (value === null || value === undefined || value === "") delete nextValues[key];
      else nextValues[key] = value as string;
      return { ...f, [file.id]: { ...cur, values: nextValues } };
    });
    setFieldErrors(({ [key]: _gone, ...rest }) => rest);
    markPending(file.id, true);
    void enqueue(async () => {
      const next = await api.patchPieceText(file.format, file.body_key, textsRef.current[file.id] ?? file.text, key, value === "" ? null : value);
      setText(file.id, next);
    })
      .catch((err) => setFieldErrors((e) => ({ ...e, [key]: errorText(err) })))
      .finally(() => markPending(file.id, false));
  };

  const onEditor = (value: string) => {
    if (!editorFile) return;
    const f = editorFile;
    if (bodyMode) {
      setBodies((b) => ({ ...b, [f.id]: value }));
      schedule(f.id, async () => {
        const next = await api.setPieceBody(f.format, f.body_key, textsRef.current[f.id] ?? f.text, value);
        setText(f.id, next);
      });
      return;
    }
    setText(f.id, value);
    if (f.format === "frontmatter" || f.format === "toml") {
      schedule(f.id, async () => {
        const r = await api.pieceFields(f.format, f.body_key, textsRef.current[f.id] ?? value);
        setFields((all) => ({ ...all, [f.id]: r }));
        setBodies((b) => ({ ...b, [f.id]: r.body }));
      });
    }
  };

  // Cambios que llegan de una propuesta del asistente (D10): se cargan como cambios sin guardar.
  const incomingDone = useRef(false);
  useEffect(() => {
    if (!incoming || !doc || incomingDone.current || !fieldsFile) return;
    incomingDone.current = true;
    const f = fieldsFile;
    void (async () => {
      for (const p of incoming.patches) {
        const next = await api.patchPieceText(f.format, f.body_key, textsRef.current[f.id], p.key, p.value).catch(() => null);
        if (next !== null) setText(f.id, next);
      }
      if (incoming.body !== null && hasBody(f)) {
        const next = await api.setPieceBody(f.format, f.body_key, textsRef.current[f.id], incoming.body).catch(() => null);
        if (next !== null) setText(f.id, next);
      }
      const r = await api.pieceFields(f.format, f.body_key, textsRef.current[f.id]).catch(() => null);
      if (r) {
        setFields((all) => ({ ...all, [f.id]: r }));
        setBodies((b) => ({ ...b, [f.id]: r.body }));
      }
      setIncomingNote(incoming.note);
      if (incoming.disk) bringFrom(incoming.disk);
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [incoming, doc]);

  // ---------- estado de edición
  const changedFiles = files.filter((f) => (texts[f.id] ?? f.text) !== f.text || pending.has(f.id));
  const usageProviders = usage?.providers?.length ? usage.providers : null;
  const providersNow = providersEdit !== undefined ? providersEdit : usageProviders;
  const sameProviders = (a: Provider[] | null, b: Provider[] | null) => (a ?? []).slice().sort().join() === (b ?? []).slice().sort().join();
  const profileOps: CompositionEdit[] = [];
  if (providersEdit !== undefined && !sameProviders(providersEdit, usageProviders)) profileOps.push({ op: "set_providers", kind, name, providers: providersEdit });
  for (const p of PROVIDERS) {
    const edit = modelEdits[p];
    if (edit === undefined) continue;
    const was = usage?.models?.[p]?.model ?? null;
    const now = edit && edit.trim() ? edit.trim() : null;
    // Sin modelo ni esfuerzo, el núcleo quita la sustitución.
    if (now !== was) profileOps.push({ op: "set_model", name, provider: p, model: now, effort: now ? ((usage?.models?.[p]?.effort as Effort | null) ?? null) : null });
  }
  const dirtyCount = changedFiles.length + profileOps.length;
  const dirty = dirtyCount > 0;

  const errors: string[] = [];
  for (const f of files) if (fields[f.id]?.error) errors.push(tr(`${f.label}: línea ${fields[f.id].error!.line}`, `${f.label}: line ${fields[f.id].error!.line}`));
  const needsDescription = (kind === "agent" || kind === "skill") && fieldsFile && editable && !headerBroken && fieldsFile.id !== "agent" ? !asText(values.description).trim() : false;
  const descriptionError = needsDescription ? (kind === "skill" ? tr("Explica cuándo debe cargarse.", "Explain when it should be loaded.") : tr("Explica cuándo debe usarse.", "Explain when it should be used.")) : null;
  if (descriptionError) errors.push(descriptionError);
  for (const e of Object.values(fieldErrors)) errors.push(e);

  useEffect(() => {
    env.onDirty(dirty);
  }, [dirty, env]);
  useEffect(() => () => env.onDirty(false), [env]);

  // ---------- guardar
  const doSave = async (force = false): Promise<boolean> => {
    if (!doc || !editable) return false;
    await flush();
    if (errors.length > 0) return false;
    setSave({ phase: "saving", since: Date.now() });
    try {
      const writes = doc.files.filter((f) => (textsRef.current[f.id] ?? f.text) !== f.text).map((f) => ({ id: f.id, text: textsRef.current[f.id], expected_hash: f.hash }));
      // Archivo y «En este perfil» en una sola operación del núcleo: todo o nada.
      let liveOnly = false;
      if (writes.length > 0 || profileOps.length > 0) {
        const outcome = await api.savePiece(target, kind, name, writes, profileOps, force);
        if (!outcome.saved) {
          setChanged({ ids: outcome.changed, theirs: null });
          setSave({ phase: "idle" });
          return false;
        }
        setSaveWarnings(outcome.warnings ?? []);
        // Solo archivos que los clientes ya usan desde el catálogo: el cambio ya está activo.
        liveOnly = !!outcome.live && profileOps.length === 0 && writes.every((w) => doc.files.find((f) => f.id === w.id)?.live);
      }
      setProvidersEdit(undefined);
      setModelEdits({});
      setChanged(null);
      setIncomingNote(null);
      setSave({ phase: "idle" });
      setSavedPending(!liveOnly);
      setSavedLive(liveOnly);
      setAnnounce(liveOnly ? tr("Guardado: ya está activo en los clientes.", "Saved: already active in the clients.") : tr("Guardado en Reins. Falta aplicar.", "Saved in Reins. Not applied yet."));
      env.onDirty(false);
      setReload((r) => r + 1);
      env.actions.changed();
      return true;
    } catch (err) {
      setSave({ phase: "error", message: errorText(err) });
      return false;
    }
  };

  const discard = () => {
    for (const { t } of Object.values(timers.current)) window.clearTimeout(t);
    timers.current = {};
    setProvidersEdit(undefined);
    setModelEdits({});
    setIncomingNote(null);
    env.onDirty(false);
    setReload((r) => r + 1);
  };

  // Teclado global: ⌘S y Esc en el orden de §12 (con D9 para la pantalla completa).
  const saveRef = useRef(doSave);
  saveRef.current = doSave;
  const escRef = useRef<() => void>(() => undefined);
  escRef.current = () => {
    if (askRemove) setAskRemove(false);
    else if (env.exit) env.onExitCancel();
    else if (env.full && !env.narrow) env.setFull(false);
    else env.onClose();
  };
  useEffect(() => {
    env.register({ escape: () => escRef.current(), save: () => void saveRef.current() });
    return () => env.register(null);
  }, [env]);

  // ---------- derivas: comparar y traer lo del disco (D11)
  const plan = env.plan;
  const nodeId = node?.id ?? `instr:${name}`;
  const literalFor = (op: Op) => files.find((f) => f.literal && f.id === op.provider) ?? null;
  const bringDisk = async (op: Op) => {
    const f = literalFor(op);
    if (!f) return;
    try {
      const disk = await api.browsePreview(op.path, "");
      if (disk.text === null) return;
      setTab("file");
      setActive(f.id);
      setFullText(true);
      setText(f.id, disk.text);
      const r = await api.pieceFields(f.format, f.body_key, disk.text);
      setFields((all) => ({ ...all, [f.id]: r }));
      setBodies((b) => ({ ...b, [f.id]: r.body }));
    } catch (err) {
      setSave({ phase: "error", message: errorText(err) });
    }
  };
  const out = usePieceFiles(nodeId, plan, true);
  /** «Conservar el cambio»: trae el archivo de ese cliente como cambios sin guardar. */
  const bringFrom = (provider: Provider) => {
    const op = plan?.ops.find((o) => o.op === "conflict" && o.provider === provider && nodeForOp(o) === nodeId);
    if (op && editable) void bringDisk(op);
  };
  const pendingApply = savedPending || out.entries.some((e) => e.op && e.op !== "unchanged" && e.op !== "conflict");

  // ---------- resumen
  const orch = new Map(status.effective.orchestrator);
  const forClient = (p: Provider) => env.filter === "both" || p === env.filter;
  const fileModel = (p: Provider): string | null => {
    const f = files.find((x) => x.id === p) ?? byId("agent");
    if (!f) return agentData?.models?.[p]?.model ?? null;
    const v = fields[f.id]?.values[modelKeys(f, p).model];
    const m = typeof v === "string" && v && v !== "inherit" ? v : null;
    return m ?? (f.id === "agent" ? agentData?.models?.[p]?.model ?? null : null);
  };
  const overrideModel = (p: Provider): string | null => {
    const e = modelEdits[p];
    if (e !== undefined) return e && e.trim() ? e.trim() : null;
    return usage?.models?.[p]?.model ?? null;
  };
  const installed = (p: Provider) => (node ? node.clients.includes(p) : true) && (!providersNow || providersNow.includes(p));

  const summary: [string, ReactNode][] = [];
  if (kind === "agent") {
    for (const p of PROVIDERS.filter(forClient)) {
      if (!installed(p)) {
        summary.push([client[p], <span className="lz-muted">{tr("No se instala", "Not installed")}</span>]);
        continue;
      }
      const over = overrideModel(p);
      const own = fileModel(p);
      summary.push([client[p], over ? tr(`${over} · solo en este perfil`, `${over} · only in this profile`) : own ? tr(`${own} · del archivo`, `${own} · from the file`) : tr(`hereda · ${orch.get(p)?.value.model ?? "el del cliente"} del agente principal`, `inherits · ${orch.get(p)?.value.model ?? "the client's"} from the main agent`)]);
    }
  } else if (node?.data.kind === "mcp") {
    const m = node.data.mcp;
    summary.push(m.type === "http" ? ["URL", <span className="lz-mono">{m.url}</span>] : [tr("Orden", "Command"), <span className="lz-mono">{[m.command, ...(m.args ?? [])].join(" ")}</span>]);
    if (m.bearer_env) summary.push([tr("Credencial", "Credential"), <>variable <span className="lz-mono">{m.bearer_env}</span></>]);
  } else if (node?.data.kind === "hook") {
    const h = node.data.hook;
    summary.push([tr("Evento", "Event"), <span className="lz-mono">{h.event}</span>], [tr("Clientes", "Clients"), node.clients.map((p) => client[p]).join(", ")]);
    const along = hookCompanions(status, node);
    if (along.length > 0) summary.push([tr("Junto a", "Alongside"), along.join(", ")]);
  } else if (node?.data.kind === "skill") {
    summary.push([tr("Clientes", "Clients"), node.clients.map((p) => client[p]).join(", ")]);
  }

  // ---------- menú ⋯
  const probeable = !!node && ["agent", "mcp", "skill"].includes(node.kind) && status.detections.some((d) => d.binary);
  const menu: MenuItem[] = [
    { kind: "item", label: tr("Pedir un cambio al asistente", "Ask the assistant for a change"), run: () => env.actions.ask(node) },
    ...(probeable && node ? [{ kind: "item", label: tr("Probar", "Test"), run: () => env.actions.probe(node) } as MenuItem] : []),
    ...(node ? [{ kind: "item", label: tr("¿De dónde sale?", "Where does it come from?"), run: () => setOrigin((o) => !o) } as MenuItem] : []),
    { kind: "item", label: tr("Mostrar en Finder", "Show in Finder"), disabled: !files[0], run: () => files[0] && api.revealPath(files[0].path).catch(() => undefined) },
    ...(kind !== "instructions" && editable && usage
      ? [{ kind: "separator" } as MenuItem, { kind: "item", label: tr("Quitar de este perfil", "Remove from this profile"), run: () => setAskRemove(true) } as MenuItem]
      : []),
  ];

  const meta = doc
    ? tr(`${KIND_NAME[kind]} · ${doc.source === "corporate" ? (env.scope === "policy" ? "Política · catálogo corporativo" : `Política «${status.policy ?? "corporativa"}» · solo lectura`) : `${env.scope === "policy" ? "Política" : "Perfil"} · catálogo personal`}`, `${KIND_NAME[kind]} · ${doc.source === "corporate" ? (env.scope === "policy" ? "Policy · corporate catalog" : `Policy “${status.policy ?? "corporate"}” · read-only`) : `${env.scope === "policy" ? "Policy" : "Profile"} · personal catalog`}`)
    : `${KIND_NAME[kind]}${node ? ` · ${layerName(node)}` : ""}`;

  // ---------- partes
  const notes = (
    <>
      {node && <MarkNotes node={node} env={env} onBringDisk={bringFrom} />}
      {doc && !doc.editable && (
        <div className="lz-note plain">
          <Icon name="lock" />
          <div className="grow">
            {doc.readonly_reason ?? tr("No se puede editar desde aquí.", "It cannot be edited from here.")}{" "}
            {node && (
              <button type="button" className="lz-link" aria-expanded={origin} onClick={() => setOrigin((o) => !o)}>
                {tr("¿De dónde sale?", "Where does it come from?")}
              </button>
            )}
          </div>
        </div>
      )}
      {doc?.personal_version && (
        <div className="lz-note plain">
          <Icon name="tri" />
          <div className="grow">{tr("Tienes una versión personal con este nombre; no se usa mientras la política la aporte.", "You have a personal version with this name; it is not used while the policy provides one.")}</div>
        </div>
      )}
      {incomingNote && (
        <div className="lz-note plain">
          <Icon name="plus" />
          <div className="grow">{incomingNote}</div>
        </div>
      )}
      {askRemove && (
        <div className="lz-ask1" role="group" aria-label={tr("Quitar de este perfil", "Remove from this profile")}>
          <Icon name="tri" />
          <span className="q">{tr("¿Quitar ", "Remove ")}{name}{tr(" de este perfil? No se borra del catálogo.", " from this profile? It is not deleted from the catalog.")}</span>
          <button
            type="button"
            className="lz-btn line"
            autoFocus
            onClick={async () => {
              try {
                await api.removeFromProfile(target, kind, name);
                env.actions.removed(tr(`«${name}» quitado de este perfil. Sigue en el catálogo.`, `“${name}” removed from this profile. It is still in the catalog.`));
              } catch (err) {
                setAskRemove(false);
                setSave({ phase: "error", message: errorText(err) });
              }
            }}
          >
            {tr("Quitar", "Remove")}
          </button>
          <button type="button" className="lz-link" onClick={() => setAskRemove(false)}>
            {tr("Cancelar", "Cancel")}
          </button>
        </div>
      )}
    </>
  );

  const summaryBlock = (
    <>
      {summary.length > 0 && (
        <dl className="lz-kv">
          {summary.map(([k, v], i) => (
            <Row key={i} k={k} v={v} />
          ))}
        </dl>
      )}
      {origin && node && <OriginBlock lines={originText(node, status)} />}
      {node && <ProbeBlock node={node} env={env} />}
    </>
  );

  // ---------- pestaña «Archivo»
  const fileTab = () => {
    if (!doc) return null;
    if (diffOn) {
      return (
        <>
          <p className="lz-hint" style={{ marginTop: 0 }}>
            {tr("Lo guardado frente a lo que has editado (− guardado · + editado).", "What is saved compared with your edits (− saved · + edited).")}
          </p>
          {changedFiles.map((f) => (
            <div key={f.id} style={{ marginBottom: 12 }}>
              <div className="lz-filecap">
                <span className="lz-mono">{f.label}</span>
              </div>
              <Code lines={compact(lineDiff(f.text, texts[f.id] ?? f.text), 3)} label={tr(`Cambios en ${f.label}`, `Changes in ${f.label}`)} />
            </div>
          ))}
          {changedFiles.length === 0 && <p className="lz-hint">{tr("Los cambios son solo de «En este perfil».", "The changes are only in “In this profile”.")}</p>}
          <button type="button" className="lz-btn line" onClick={() => setDiffOn(false)}>
            {tr("Seguir editando", "Keep editing")}
          </button>
        </>
      );
    }
    const ro = !editable;
    return (
      <>
        {kind === "agent" && agentFiles.length > 1 && (
          <div className="lz-seg lz-fileseg" role="group" aria-label={tr("Archivo del cliente", "Client file")}>
            {agentFiles.map((f) => (
              <button key={f.id} type="button" aria-pressed={(active ?? agentFiles[0].id) === f.id} onClick={() => setActive(f.id)}>
                {f.id === "claude" ? "Claude Code" : f.id === "codex" ? "Codex" : "Reins"}
              </button>
            ))}
          </div>
        )}
        {kind === "agent" && descriptionsDiffer() && editable && (
          <div className="lz-note plain">
            <Icon name="tri" />
            <div className="grow">
              {tr("Es distinta en ", "It is different in ")}{active === "codex" ? "Claude Code" : "Codex"}.{" "}
              <button type="button" className="lz-link" onClick={useDescriptionInBoth}>
                {tr("Usar esta en los dos", "Use this one in both")}
              </button>
            </div>
          </div>
        )}
        {headerBroken && (
          <div className="lz-note warn">
            <Icon name="tri" />
            <div className="grow">{tr("Corrige el archivo para editar los campos.", "Fix the file to edit the fields.")}</div>
          </div>
        )}
        {fieldsFile &&
          (short ? (
            // En ventanas bajas los campos se pliegan para que el editor quede a la vista con un
            // solo clic (criterio reins-piece-one-click a 860 × 560).
            <details className="lz-fold">
              <summary>{tr("Campos de la cabecera", "Header fields")}</summary>
              {ro || headerBroken ? readonlyFields() : editableFields(fieldsFile)}
            </details>
          ) : ro || headerBroken ? (
            readonlyFields()
          ) : (
            editableFields(fieldsFile)
          ))}
        {editorFile && (
          <>
            {editorFile.live && editable && (
              <div className="lz-note warn">
                <Icon name="tri" />
                <div className="grow">{tr("Los clientes ya usan este archivo directamente: el cambio surte efecto al guardar, sin aplicar.", "The clients already use this file directly: the change takes effect when you save, without applying.")}</div>
              </div>
            )}
            <div className="lz-filecap">
              <span className="lz-mono" title={editorFile.path}>
                {tildePath(editorFile.path)}
              </span>
              <span className="lz-actions" style={{ margin: 0 }}>
                {kind === "instructions" && (
                  <button type="button" className="lz-link muted" aria-pressed={preview} onClick={() => setPreview((v) => !v)}>
                    {tr("Vista previa", "Preview")}
                  </button>
                )}
                {fieldsFile && fieldsFile.format !== "markdown" && (
                  <button type="button" className="lz-link muted" aria-pressed={fullText} onClick={() => void flush().then(() => setFullText((v) => !v))}>
                    {tr("Texto completo", "Full text")}
                  </button>
                )}
              </span>
            </div>
            {preview && kind === "instructions" ? (
              <div className="lz-md">
                <Markdown text={texts[editorFile.id] ?? editorFile.text} />
              </div>
            ) : ro ? (
              <Code lines={(bodyMode ? fields[editorFile.id]?.body ?? "" : texts[editorFile.id] ?? editorFile.text).split("\n").map((text) => ({ text, op: " " as const }))} label={tr(`${editorLabel(editorFile)} (solo lectura)`, `${editorLabel(editorFile)} (read-only)`)} />
            ) : (
              <CodeEditor
                value={bodyMode ? bodies[editorFile.id] ?? fields[editorFile.id]?.body ?? "" : texts[editorFile.id] ?? editorFile.text}
                onChange={onEditor}
                label={editorLabel(editorFile)}
                errorLine={!bodyMode ? fields[editorFile.id]?.error?.line ?? null : null}
                describedBy={!bodyMode && fields[editorFile.id]?.error ? errId : undefined}
                minHeight={short ? 180 : env.full && !env.sheet ? 520 : 300}
              />
            )}
            {!bodyMode && fields[editorFile.id]?.error && (
              <p id={errId} className="lz-ferr" style={{ marginTop: 6 }}>
                {tr("Línea ", "Line ")}{fields[editorFile.id].error!.line}: {fields[editorFile.id].error!.message}
              </p>
            )}
            {!preview && <p className="lz-hint">{editorHint(editorFile)}</p>}
          </>
        )}
        {kind === "mcp" && !fullText && fieldsFile && (
          <div className="lz-filecap">
            <span className="lz-mono" title={fieldsFile.path}>
              {tildePath(fieldsFile.path)}
            </span>
            <button type="button" className="lz-link muted" aria-pressed={false} onClick={() => setFullText(true)}>
              {tr("Texto completo", "Full text")}
            </button>
          </div>
        )}
        {kind === "hook" && !fullText && !byId("script") && fieldsFile && (
          <div className="lz-filecap">
            <span className="lz-muted">{tr("Sin script: el hook ejecuta la orden tal cual.", "No script: the hook runs the command as is.")}</span>
            <button type="button" className="lz-link muted" aria-pressed={false} onClick={() => setFullText(true)}>
              {tr("Texto completo", "Full text")}
            </button>
          </div>
        )}
        {kind === "agent" && agentData?.contract && (
          <details className="lz-fold" open={contractOpen} onToggle={(e) => setContractOpen((e.target as HTMLDetailsElement).open)}>
            <summary>{tr("Contrato · ", "Contract · ")}{contractText()}</summary>
            <div className="in">
              {(agentData.contract.receives ?? []).length > 0 && (
                <p>
                  {tr("Recibe: ", "Receives: ")}<span className="lz-mono">{agentData.contract.receives!.join(", ")}</span>
                </p>
              )}
              {(agentData.contract.returns?.sections ?? []).length > 0 && (
                <p>
                  {tr("Devuelve: ", "Returns: ")}<span className="lz-mono">{agentData.contract.returns!.sections!.join(", ")}</span>
                </p>
              )}
              <p className="lz-hint">{tr("El contrato se edita en el texto del archivo.", "The contract is edited in the file's text.")}</p>
            </div>
          </details>
        )}
        {extras.length > 0 && (
          <div className="lz-block">
            <h3>{tr("Otros archivos de la skill", "Other files in the skill")}</h3>
            <p className="lz-hint" style={{ marginTop: 0 }}>
              {tr("Solo lectura en esta versión.", "Read-only in this version.")}{" "}
              <button type="button" className="lz-link muted" onClick={() => files[0] && api.revealPath(files[0].path.replace(/\/[^/]+$/, "")).catch(() => undefined)}>
                {tr("Mostrar en Finder", "Show in Finder")}
              </button>
            </p>
            <ul className="lz-list">
              {extras.map((f) => (
                <li key={f.id}>
                  <button type="button" aria-expanded={extra === f.id} onClick={() => setExtra(extra === f.id ? null : f.id)}>
                    <span className="lz-mono">{f.label}</span>
                    <span className="r">{extra === f.id ? tr("Ocultar", "Hide") : tr("Ver", "View")}</span>
                  </button>
                  {extra === f.id && <Code lines={f.text.split("\n").map((text) => ({ text, op: " " as const }))} label={tr(`${f.label} (solo lectura)`, `${f.label} (read-only)`)} />}
                </li>
              ))}
            </ul>
          </div>
        )}
      </>
    );
  };

  function editorLabel(f: PieceFile): string {
    if (kind === "instructions") return tr(`Texto del bloque ${name}`, `Text of the block ${name}`);
    if (f.format === "script") return tr(`Script de ${name} (${baseName(f.path)})`, `Script of ${name} (${baseName(f.path)})`);
    if (!bodyMode) return tr(`Texto completo de ${baseName(f.path)} (${name})`, `Full text of ${baseName(f.path)} (${name})`);
    return tr(`Instrucciones de ${name} (cuerpo de ${baseName(f.path)})`, `Instructions of ${name} (body of ${baseName(f.path)})`);
  }
  function editorHint(f: PieceFile): string {
    const dest = out.entries.find((e) => e.wholeFile && e.provider === f.id)?.path;
    if (f.literal && dest) return tr(`Se instala tal cual en ${tildePath(dest)}. Los campos de arriba son la cabecera de este mismo archivo.`, `Installed as is in ${tildePath(dest)}. The fields above are the header of this same file.`);
    if (kind === "instructions") return tr("Se suma a las instrucciones en el orden de la lista. Afecta a todos los perfiles que usan este bloque.", "Added to the instructions in list order. It affects every profile that uses this block.");
    if (f.format === "script") return tr("El hook ejecuta este script. Afecta a todos los perfiles que usan el hook.", "The hook runs this script. It affects every profile that uses the hook.");
    return fieldsFile && f === fieldsFile && bodyMode ? tr("Los campos de arriba son la cabecera de este mismo archivo.", "The fields above are the header of this same file.") : tr("Es el mismo archivo que los campos: no son dos versiones.", "It is the same file as the fields, not a second version.");
  }
  function contractText(): string {
    const c = agentData?.contract;
    const r = c?.receives?.length ?? 0;
    const s = c?.returns?.sections?.length ?? 0;
    return tr(`Recibe ${r} ${r === 1 ? "campo" : "campos"} · devuelve ${s} ${s === 1 ? "sección" : "secciones"}`, `Receives ${r} ${r === 1 ? "field" : "fields"} · returns ${s} ${s === 1 ? "section" : "sections"}`);
  }
  function descriptionsDiffer(): boolean {
    const a = fields.claude?.values.description;
    const b = fields.codex?.values.description;
    return a !== undefined && b !== undefined && asText(a).trim() !== asText(b).trim() && (active === "claude" || active === "codex");
  }
  function useDescriptionInBoth() {
    const other = byId(active === "claude" ? "codex" : "claude");
    if (other) applyField(other, "description", values.description ?? null);
  }

  const otherKeys = Object.keys(values).filter((k) => !knownKeys(kind, fieldsFile).includes(k) && k !== fieldsFile?.body_key && !k.startsWith("models."));
  const otherRow = otherKeys.length > 0 && (
    <div className="f wide">
      <span className="lz-flabel">{tr("Otros campos del archivo", "Other fields in the file")}</span>
      <div className="ro">
        {otherKeys.map((k, i) => (
          <span key={k}>
            {i > 0 && " · "}
            <span className="lz-mono">{k}</span>
          </span>
        ))}{" "}
        <span className="lz-muted">{tr("— se editan en el texto", "— edited in the text")}</span>
      </div>
    </div>
  );

  function readonlyFields() {
    const rows: [string, ReactNode][] = [];
    if (values.description !== undefined) rows.push([kind === "skill" ? tr("Cuándo se carga", "When it is loaded") : tr("Cuándo usarlo", "When to use it"), asText(values.description)]);
    for (const k of knownKeys(kind, fieldsFile)) {
      if (k === "description" || k === "name" || k === fieldsFile?.body_key || values[k] === undefined) continue;
      rows.push([KEY_LABEL[k] ?? k, <span className="lz-mono">{asText(values[k])}</span>]);
    }
    if (otherKeys.length) rows.push([tr("Otros campos", "Other fields"), <span className="lz-mono">{otherKeys.join(" · ")}</span>]);
    return rows.length ? (
      <dl className="lz-kv">
        {rows.map(([k, v], i) => (
          <Row key={i} k={k} v={v} />
        ))}
      </dl>
    ) : null;
  }

  function editableFields(f: PieceFile) {
    const set = (key: string) => (v: unknown) => applyField(f, key, v);
    const str = (key: string) => asText(values[key]);
    if (kind === "agent") {
      // En agent.toml el modelo vive en la tabla `models`: el núcleo no edita tablas desde los
      // campos, así que se cambia en el texto (y en «En este perfil» para este perfil).
      const ps = f.id === "agent" ? [] : ([f.id] as Provider[]);
      return (
        <div className="lz-form lz-fields">
          <Field label={tr("Cuándo usarlo", "When to use it")} wide error={descriptionError} hint={tr("El agente principal lee esta frase para decidir si le delega una tarea.", "The main agent reads this sentence to decide whether to delegate a task to it.")}>
            {(id, d) => <textarea id={id} rows={2} aria-describedby={d} aria-invalid={descriptionError ? true : undefined} value={str("description")} onChange={(e) => set("description")(e.target.value)} />}
          </Field>
          {ps.map((p) => {
            const keys = modelKeys(f, p);
            const over = overrideModel(p);
            const mv = str(keys.model);
            return [
              <Field key={`m${p}`} label={tr(`Modelo en ${client[p]}`, `Model in ${client[p]}`)} hint={over ? tr(`En este perfil se usa ${over}. Cámbialo en «En este perfil».`, `This profile uses ${over}. Change it in “In this profile”.`) : undefined} error={fieldErrors[keys.model]}>
                {(id, d) => (
                  <>
                    <input
                      id={id}
                      aria-describedby={d}
                      list={`${id}-models`}
                      placeholder={tr("Heredar del agente principal", "Inherit from the main agent")}
                      value={mv === "inherit" ? "" : mv}
                      onChange={(e) => set(keys.model)(e.target.value || null)}
                    />
                    <datalist id={`${id}-models`}>
                      {(suggested[p] ?? []).filter((m) => m !== "inherit").map((m) => (
                        <option key={m} value={m} />
                      ))}
                    </datalist>
                  </>
                )}
              </Field>,
              <Field key={`e${p}`} label={tr(`Esfuerzo en ${client[p]}`, `Effort in ${client[p]}`)} error={fieldErrors[keys.effort]}>
                {(id, d) => (
                  <select id={id} aria-describedby={d} value={str(keys.effort)} onChange={(e) => set(keys.effort)(e.target.value || null)}>
                    <option value="">{tr("Heredar", "Inherit")}</option>
                    {EFFORTS.map((x) => (
                      <option key={x} value={x}>
                        {EFFORT_LABEL[x] ?? x}
                      </option>
                    ))}
                  </select>
                )}
              </Field>,
            ];
          })}
          {f.id === "agent" && (
            <div className="f wide">
              <span className="lz-flabel">{tr("Modelo por cliente", "Model per client")}</span>
              <div className="ro">
                {PROVIDERS.filter((p) => installed(p))
                  .map((p) => tr(`${client[p]}: ${agentData?.models?.[p]?.model ?? "hereda"}`, `${client[p]}: ${agentData?.models?.[p]?.model ?? "inherits"}`))
                  .join(" · ")}{" "}
                <span className="lz-muted">{tr("— tabla models, se edita en el texto", "— models table, edited in the text")}</span>
              </div>
            </div>
          )}
          {otherRow}
        </div>
      );
    }
    if (kind === "skill") {
      return (
        <div className="lz-form lz-fields">
          <div className="f wide">
            <span className="lz-flabel">{tr("Nombre", "Name")}</span>
            <div className="ro">
              <span className="lz-mono">{name}</span> <span className="lz-muted">{tr("— es la carpeta de la skill", "— it is the skill's folder")}</span>
            </div>
          </div>
          <Field label={tr("Cuándo se carga", "When it is loaded")} wide error={descriptionError} hint={tr("El cliente lee esta frase para decidir si carga la skill.", "The client reads this sentence to decide whether to load the skill.")}>
            {(id, d) => <textarea id={id} rows={2} aria-describedby={d} aria-invalid={descriptionError ? true : undefined} value={str("description")} onChange={(e) => set("description")(e.target.value)} />}
          </Field>
          {otherRow}
        </div>
      );
    }
    if (kind === "mcp") {
      const type = str("type") === "stdio" ? "stdio" : "http";
      return (
        <div className="lz-form lz-fields">
          <div className="f wide">
            <span className="lz-flabel" id={`${errId}-type`}>
              {tr("Transporte", "Transport")}
            </span>
            <div className="lz-seg lz-fileseg" role="group" aria-labelledby={`${errId}-type`}>
              {(["http", "stdio"] as const).map((t) => (
                <button key={t} type="button" aria-pressed={type === t} onClick={() => set("type")(t)}>
                  {t}
                </button>
              ))}
            </div>
          </div>
          {type === "http" ? (
            <Field label="URL" wide error={fieldErrors.url}>
              {(id, d) => <input id={id} className="lz-mono" aria-describedby={d} value={str("url")} onChange={(e) => set("url")(e.target.value || null)} />}
            </Field>
          ) : (
            <>
              <Field label={tr("Orden", "Command")} error={fieldErrors.command}>
                {(id, d) => <input id={id} className="lz-mono" aria-describedby={d} value={str("command")} onChange={(e) => set("command")(e.target.value || null)} />}
              </Field>
              <Field label={tr("Argumentos", "Arguments")} hint={tr("Separados por espacios.", "Separated by spaces.")} error={fieldErrors.args}>
                {(id, d) => (
                  <input
                    id={id}
                    className="lz-mono"
                    aria-describedby={d}
                    value={Array.isArray(values.args) ? values.args.join(" ") : str("args")}
                    onChange={(e) => set("args")(e.target.value.trim() ? e.target.value.split(/\s+/).filter(Boolean) : null)}
                  />
                )}
              </Field>
            </>
          )}
          <Field label={tr("Credencial (nombre de la variable)", "Credential (variable name)")} hint={tr("Reins nunca guarda su valor.", "Reins never stores its value.")} error={fieldErrors.bearer_env}>
            {(id, d) => <input id={id} className="lz-mono" aria-describedby={d} placeholder={tr("MI_SERVICIO_TOKEN", "MY_SERVICE_TOKEN")} value={str("bearer_env")} onChange={(e) => set("bearer_env")(e.target.value || null)} />}
          </Field>
          <Field label="Variables" hint={tr("Separadas por comas.", "Separated by commas.")} error={fieldErrors.env_vars}>
            {(id, d) => (
              <input
                id={id}
                className="lz-mono"
                aria-describedby={d}
                value={Array.isArray(values.env_vars) ? values.env_vars.join(", ") : str("env_vars")}
                onChange={(e) => set("env_vars")(e.target.value.trim() ? e.target.value.split(",").map((x) => x.trim()).filter(Boolean) : null)}
              />
            )}
          </Field>
          {otherRow}
        </div>
      );
    }
    if (kind === "hook") {
      return (
        <div className="lz-form lz-fields">
          <Field label={tr("Evento", "Event")} error={fieldErrors.event}>
            {(id, d) => (
              <>
                <input id={id} className="lz-mono" list={`${id}-ev`} aria-describedby={d} value={str("event")} onChange={(e) => set("event")(e.target.value)} />
                <datalist id={`${id}-ev`}>
                  {EVENTS.map((ev) => (
                    <option key={ev} value={ev} />
                  ))}
                </datalist>
              </>
            )}
          </Field>
          <Field label={tr("Filtro", "Filter")} error={fieldErrors.matcher}>
            {(id, d) => <input id={id} className="lz-mono" aria-describedby={d} placeholder={tr("cualquier herramienta", "any tool")} value={str("matcher")} onChange={(e) => set("matcher")(e.target.value || null)} />}
          </Field>
          <Field label={tr("Tiempo máximo (segundos)", "Timeout (seconds)")} error={fieldErrors.timeout}>
            {(id, d) => <input id={id} inputMode="numeric" aria-describedby={d} value={str("timeout")} onChange={(e) => set("timeout")(/^\d+$/.test(e.target.value) ? Number(e.target.value) : null)} />}
          </Field>
          <Field label={tr("Orden", "Command")} wide error={fieldErrors.command} hint={tr("{dir} es la carpeta del hook en el catálogo.", "{dir} is the hook's folder in the catalog.")}>
            {(id, d) => <input id={id} className="lz-mono" aria-describedby={d} value={str("command")} onChange={(e) => set("command")(e.target.value)} />}
          </Field>
          {otherRow}
        </div>
      );
    }
    return null;
  }

  // ---------- pestaña «En este perfil»
  const profileTab = () => {
    if (!doc) return null;
    const ro = !editable;
    const used = usage !== null;
    const agentsUsing = (list: "skills" | "mcp" | "hooks") => status.effective.agents.filter((a) => (a.value[list] ?? []).includes(name)).map((a) => a.value.name);
    const receivers = model.edges.filter((e) => e.to === node?.id && (e.kind === "base" || e.kind === "delegate")).map((e) => model.nodes[e.from]?.name ?? e.from);
    return (
      <>
        <p className="lz-hint" style={{ marginTop: 0 }}>
          {tr("Solo afecta a este perfil. El archivo de la pieza se cambia en «Archivo».", "Only affects this profile. The piece's file is changed in “File”.")}
        </p>
        {!used && <p className="lz-lead">{tr("Este perfil no usa la pieza.", "This profile does not use the piece.")}</p>}
        {used && kind !== "instructions" && (
          <div className="lz-block" style={{ marginTop: 8 }}>
            <h3>{tr("Se instala en", "Installed in")}</h3>
            {PROVIDERS.map((p) => (
              <label key={p} className="lz-check">
                <input
                  type="checkbox"
                  // Al menos un cliente: «ninguno» no es un estado válido (el núcleo lo rechaza).
                  disabled={ro || (!!providersNow && providersNow.length === 1 && providersNow.includes(p))}
                  checked={!providersNow || providersNow.includes(p)}
                  onChange={(e) => {
                    const cur = providersNow ?? PROVIDERS;
                    const next = e.target.checked ? [...new Set([...cur, p])] : cur.filter((x) => x !== p);
                    setProvidersEdit(next.length === PROVIDERS.length ? null : next);
                  }}
                />{" "}
                {client[p]}
              </label>
            ))}
          </div>
        )}
        {used && kind === "agent" && (
          <div className="lz-block">
            <h3>{tr("Modelo en este perfil", "Model in this profile")}</h3>
            {PROVIDERS.filter((p) => installed(p)).map((p) => (
              <ModelOverride
                key={p}
                provider={p}
                fileModel={fileModel(p)}
                value={overrideModel(p)}
                editing={modelEdits[p] !== undefined}
                allowed={doc.model_override[p] && !ro}
                suggestions={suggested[p] ?? []}
                onChange={(v) => setModelEdits((m) => ({ ...m, [p]: v }))}
              />
            ))}
          </div>
        )}
        {used && kind === "agent" && agentData && (
          <div className="lz-block">
            <h3>{tr("Conexiones", "Connections")}</h3>
            {connections(agentData).length === 0 && <p className="lz-hint" style={{ marginTop: 0 }}>{tr("Sin piezas propias: usa las del agente principal.", "No pieces of its own: it uses the main agent's.")}</p>}
            {connections(agentData).length > 0 && (
              <ul className="lz-list with-actions lz-conn">
                {connections(agentData).map((c) => (
                  <li key={c.id}>
                    <button type="button" onClick={() => model.nodes[c.id] && env.actions.open(c.id)}>
                      <span>
                        {c.name} <span className="lz-muted">· {c.what}</span>
                      </span>
                      <span className="r">{c.scope}</span>
                    </button>
                    {!ro && (
                      <button
                        type="button"
                        className="lz-link muted"
                        aria-label={tr(`Desconectar ${c.name} de ${name}`, `Disconnect ${c.name} from ${name}`)}
                        onClick={async () => {
                          try {
                            await api.editComposition(target, { op: "disconnect", kind: c.kind, name: c.name, from: name });
                            env.actions.changed(tr(`«${c.name}» desconectado de ${name}.`, `“${c.name}” disconnected from ${name}.`));
                          } catch (err) {
                            setSave({ phase: "error", message: errorText(err) });
                          }
                        }}
                      >
                        {tr("Desconectar", "Disconnect")}
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}
            {!ro && (
              <button type="button" className="lz-btn line" onClick={env.actions.openCatalog}>
                {tr("Añadir una pieza", "Add a piece")}
              </button>
            )}
          </div>
        )}
        {used && kind === "agent" && agentData && (
          <div className="lz-block">
            <h3>{tr("Delegación", "Delegation")}</h3>
            <dl className="lz-kv">
              <Row k={tr("Recibe de", "Receives from")} v={receivers.length ? receivers.join(", ") : <span className="lz-muted">{tr("Nadie", "Nobody")}</span>} />
              <Row k={tr("Delega en", "Delegates to")} v={agentData.delegates?.length ? agentData.delegates.join(", ") : <span className="lz-muted">{tr("Nadie", "Nobody")}</span>} />
              {agentData.contract && (
                <Row
                  k={tr("Contrato", "Contract")}
                  v={
                    <>
                      {contractText()}{" "}
                      <button
                        type="button"
                        className="lz-link"
                        onClick={() => {
                          setTab("file");
                          setContractOpen(true);
                        }}
                      >
                        {tr("Ver", "View")}
                      </button>
                    </>
                  }
                />
              )}
            </dl>
          </div>
        )}
        {used && kind !== "agent" && kind !== "instructions" && (
          <div className="lz-block">
            <h3>{tr("Para quién", "Who it is for")}</h3>
            {(() => {
              const list = kind === "skill" ? agentsUsing("skills") : kind === "mcp" ? agentsUsing("mcp") : agentsUsing("hooks");
              const exclusive = node?.data.kind === "mcp" && node.data.mcp.exclusive;
              return (
                <dl className="lz-kv">
                  <Row k={tr("Alcance", "Scope")} v={exclusive ? tr(`Solo ${list.join(", ") || "un subagente"}`, `Only ${list.join(", ") || "one subagent"}`) : tr("Para todos", "For everyone")} />
                  {kind === "skill" && list.length > 0 && <Row k={tr("Precargada en", "Preloaded in")} v={list.join(", ")} />}
                  {kind === "mcp" && node?.data.kind === "mcp" && node.data.mcp.codex_fallback && (
                    <Row k={tr("En Codex", "In Codex")} v={node.data.mcp.codex_fallback === "global" ? tr("Para todos (Codex no lo limita a un subagente)", "For everyone (Codex does not limit it to a subagent)") : tr("No se instala", "Not installed")} />
                  )}
                  {kind === "hook" && <Row k={tr("En Codex", "In Codex")} v={tr("Solo para todos", "Only for everyone")} />}
                </dl>
              );
            })()}
          </div>
        )}
      </>
    );
  };

  function connections(a: NonNullable<typeof agentData>) {
    const mcpAll = status.effective.mcp;
    return [
      ...(a.skills ?? []).map((s) => ({ id: `skill:${s}`, kind: "skill" as PieceKind, name: s, what: tr("skill precargada", "preloaded skill"), scope: tr("Solo este subagente", "Only this subagent") })),
      ...(a.mcp ?? []).map((m) => ({
        id: `mcp:${m}`,
        kind: "mcp" as PieceKind,
        name: m,
        what: "MCP",
        scope: mcpAll.find((x) => x.value.name === m)?.value.exclusive ? tr("Solo este subagente · Codex no lo puede limitar", "Only this subagent · Codex cannot limit it") : tr("Para todos", "For everyone"),
      })),
      ...(a.hooks ?? []).map((h) => ({ id: `hook:${h}`, kind: "hook" as PieceKind, name: h, what: "hook", scope: tr("Solo este subagente · Claude Code", "Only this subagent · Claude Code") })),
    ];
  }

  // ---------- pie
  const reasonId = `${errId}-reason`;
  const saving = save.phase === "saving";
  const reason = errors.length ? tr(`Corrige ${errors.length} ${errors.length === 1 ? "error" : "errores"} para guardar`, `Fix ${errors.length} ${errors.length === 1 ? "error" : "errors"} to save`) : tr("Sin cambios", "No changes");
  const footer = !doc ? null : !editable ? (
    <div className="lz-pf">
      <span className="state">{tr("Solo lectura", "Read-only")}</span>
      {probeable && node && (
        <button type="button" className="lz-btn line" onClick={() => env.actions.probe(node)}>
          {tr("Probar", "Test")}
        </button>
      )}
    </div>
  ) : (
    <div className="lz-pf">
      {saveWarnings.length > 0 && (
        <div className="lz-note warn" role="status">
          <Icon name="tri" />
          <div className="grow">{tr("Guardado, con avisos: ", "Saved, with warnings: ")}{saveWarnings.join(" ")}</div>
        </div>
      )}
      {doc.used_by.length > 0 && (
        <p className="shared">
          {tr("También la usa ", "Also used by ")}{doc.used_by.length === 1 ? tr("el perfil", "the profile") : tr("los perfiles", "the profiles")} {doc.used_by.map((p) => tr(`«${p}»`, `“${p}”`)).join(", ")}{tr(": el cambio del archivo le llega también.", ": the file change reaches it too.")}
        </p>
      )}
      {dirty ? (
        <span className="state dirty">
          {dirtyCount} {dirtyCount === 1 ? tr("cambio sin guardar", "unsaved change") : tr("cambios sin guardar", "unsaved changes")}
        </span>
      ) : savedLive && !pendingApply ? (
        <span className="state">{tr("Guardado · ya está activo en los clientes", "Saved · already active in the clients")}</span>
      ) : pendingApply ? (
        <span className="state">
          {tr("Guardado en Reins · falta aplicar", "Saved in Reins · not applied yet")}{" "}
          <button type="button" className="lz-link" onClick={env.actions.review}>
            {tr("Revisar y aplicar", "Review and apply")}
          </button>
        </span>
      ) : (
        <span className="state">{tr("Al día en Reins", "Up to date in Reins")}</span>
      )}
      {dirty && (
        <button type="button" className="lz-link" aria-pressed={diffOn} onClick={() => void flush().then(() => { setTab("file"); setDiffOn((v) => !v); })}>
          {tr("Ver cambios", "View changes")}
        </button>
      )}
      {dirty ? (
        <button type="button" className="lz-btn line" onClick={discard} disabled={saving}>
          {tr("Descartar", "Discard")}
        </button>
      ) : (
        <button type="button" className="lz-btn" onClick={() => env.actions.ask(node)}>
          {tr("Pedir un cambio", "Ask for a change")}
        </button>
      )}
      {!(pendingApply && !dirty) && (
        <button type="button" className="lz-btn primary" disabled={!dirty || errors.length > 0 || saving} aria-describedby={!dirty || errors.length ? reasonId : undefined} onClick={() => void doSave()}>
          {saving ? (
            <>
              {tr("Guardando…", "Saving…")}{Date.now() - (save as { since: number }).since > 2000 && <> <Elapsed start={(save as { since: number }).since} /> s</>}
            </>
          ) : (
            <>
              {tr("Guardar ", "Save ")}<kbd className="lz-kbd-in">⌘S</kbd>
            </>
          )}
        </button>
      )}
      <span id={reasonId} className="lz-sr">
        {reason}
      </span>
    </div>
  );

  const bottom = (
    <>
      {changed && (
        <div className="lz-note err lz-pnote" role="alert">
          <Icon name="error" />
          <div className="grow">
            <b>{tr("Cambió mientras editabas.", "It changed while you were editing.")}</b>{tr(" Alguien guardó otra versión de este archivo. No se ha guardado nada.", " Someone saved another version of this file. Nothing was saved.")}
            <div className="lz-actions" style={{ marginTop: 6 }}>
              <button
                type="button"
                className="lz-btn line"
                aria-expanded={!!changed.theirs}
                onClick={async () => {
                  if (changed.theirs) return setChanged({ ...changed, theirs: null });
                  try {
                    setChanged({ ...changed, theirs: await api.readPiece(target, kind, name) });
                  } catch (err) {
                    setSave({ phase: "error", message: errorText(err) });
                  }
                }}
              >
                {tr("Ver las dos versiones", "View both versions")}
              </button>
              <button type="button" className="lz-link" onClick={discard}>
                {tr("Recargar y perder mis cambios", "Reload and lose my changes")}
              </button>
              <button type="button" className="lz-link" onClick={() => void doSave(true)}>
                {tr("Guardar encima", "Save over it")}
              </button>
            </div>
            {changed.theirs && (
              <div className="lz-twover">
                {changed.ids.map((id) => {
                  const theirs = changed.theirs!.files.find((f) => f.id === id);
                  return (
                    <div key={id}>
                      <p className="lz-hint">{theirs?.label ?? id}{tr(": − la otra versión · + la tuya", ": − the other version · + yours")}</p>
                      <Code lines={compact(lineDiff(theirs?.text ?? "", texts[id] ?? ""), 2)} />
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      )}
      {save.phase === "error" && (
        <div className="lz-note err lz-pnote" role="alert">
          <Icon name="error" />
          <div className="grow">{save.message}</div>
        </div>
      )}
      {env.exit && dirty && (
        <ExitConfirm
          name={name}
          onKeep={env.onExitCancel}
          onDiscard={() => {
            const run = env.exit!;
            discard();
            run();
          }}
          onSave={async () => {
            const run = env.exit!;
            if (await doSave()) run();
          }}
        />
      )}
      {footer}
      <span className="lz-sr" role="status">
        {announce}
      </span>
    </>
  );

  // ---------- composición
  const hasProfileTab = kind !== "instructions";
  const twoColumns = env.full && !env.sheet && !env.oneColumn;
  const tabs = [
    { id: "file", label: tr("Archivo", "File") },
    ...(hasProfileTab && !twoColumns ? [{ id: "profile", label: tr("En este perfil", "In this profile") }] : []),
    { id: "out", label: tr("Lo que se escribe", "What is written") },
  ];
  const current = tabs.some((t) => t.id === tab) ? tab : "file";
  const content =
    loadError !== null ? (
      <div className="lz-note err" role="alert">
        <Icon name="error" />
        <div className="grow">
          {tr("No se pudo leer ", "Could not read ")}{name}: {loadError}
          <div className="lz-actions">
            <button type="button" className="lz-link" onClick={() => setReload((r) => r + 1)}>
              {tr("Reintentar", "Try again")}
            </button>
          </div>
        </div>
      </div>
    ) : !doc ? (
      <p className="lz-hint" role="status">
        {tr("Leyendo ", "Reading ")}{name}… <Loading since={loadingSince} />
      </p>
    ) : current === "file" ? (
      fileTab()
    ) : current === "profile" ? (
      profileTab()
    ) : (
      <OutTab out={out} literal={editable ? (op) => literalFor(op) !== null : () => false} onCompare={env.actions.compare} onBringDisk={(op) => void bringDisk(op)} />
    );

  const panelTabs = (
    <Tabs tabs={tabs} current={current} onChange={(t) => { setTab(t); setDiffOn(false); }} idPrefix="pv" label={tr(`Secciones de ${name}`, `Sections of ${name}`)} />
  );
  const tabPanel = (
    <div className="lz-pb" id={`pv-${current}`} role="tabpanel" aria-labelledby={`pv-tab-${current}`}>
      {content}
    </div>
  );

  return (
    <>
      <PieceHead env={env} title={name} meta={meta} titleRef={title} menu={menu} menuLabel={tr(`Más acciones de ${name}`, `More actions for ${name}`)} />
      {env.sheet ? (
        <div className="lz-pb">
          {notes}
          {summaryBlock}
        </div>
      ) : twoColumns ? (
        <div className="lz-piece-grid">
          <aside aria-label={tr("En este perfil", "In this profile")}>
            {notes}
            {summaryBlock}
            {hasProfileTab && (
              <>
                <h3 className="lz-gh3">{tr("En este perfil", "In this profile")}</h3>
                {profileTab()}
              </>
            )}
            {kind === "instructions" && <InstructionsNav env={env} current={name} />}
          </aside>
          <div>
            {panelTabs}
            {tabPanel}
            {bottom}
          </div>
        </div>
      ) : env.full && env.oneColumn ? (
        // Pantalla completa en una columna (ventana mínima): el resumen se desplaza con el
        // contenido para dejar sitio al editor.
        <>
          <div className="lz-pb lz-onecol">
            <div className="lz-piece-sum inline">
              {notes}
              {summaryBlock}
            </div>
            {panelTabs}
            <div id={`pv-${current}`} role="tabpanel" aria-labelledby={`pv-tab-${current}`}>
              {content}
            </div>
          </div>
          {bottom}
        </>
      ) : (
        <>
          <div className="lz-piece-sum">
            {notes}
            {summaryBlock}
          </div>
          {panelTabs}
          {tabPanel}
          {bottom}
        </>
      )}
    </>
  );
}

/** «Leyendo…» con los segundos transcurridos a partir de 2 s. */
function Loading({ since }: { since: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, []);
  return now - since > 2000 ? <>{Math.floor((now - since) / 1000)} s</> : null;
}

/** Modelo que sustituye el perfil a la pieza en un cliente (D2). */
function ModelOverride({
  provider,
  fileModel,
  value,
  editing,
  allowed,
  suggestions,
  onChange,
}: {
  provider: Provider;
  fileModel: string | null;
  value: string | null;
  editing: boolean;
  allowed: boolean;
  suggestions: string[];
  onChange: (value: string | null) => void;
}) {
  const id = useId();
  const reasonId = `${id}-why`;
  if (value !== null || editing) {
    return (
      <div className="lz-form" style={{ marginBottom: 8 }}>
        <label htmlFor={id}>
          {client[provider]}{tr(": se sustituye solo en este perfil", ": overridden only in this profile")}
        </label>
        <div className="lz-inline">
          <input id={id} list={`${id}-l`} value={value ?? ""} placeholder={fileModel ?? tr("modelo", "model")} onChange={(e) => onChange(e.target.value)} />
          <datalist id={`${id}-l`}>
            {suggestions.filter((m) => m !== "inherit").map((m) => (
              <option key={m} value={m} />
            ))}
          </datalist>
          <button type="button" className="lz-link muted" onClick={() => onChange(null)}>
            {tr("Quitar la sustitución", "Remove the override")}
          </button>
        </div>
      </div>
    );
  }
  return (
    <p className="lz-hint" style={{ margin: "0 0 6px" }}>
      {client[provider]}{tr(": usa el del archivo (", ": uses the one from the file (")}{fileModel ?? tr("hereda", "inherits")}).{" "}
      <button type="button" className="lz-link" disabled={!allowed} aria-describedby={allowed ? undefined : reasonId} onClick={() => onChange(fileModel ?? "")}>
        {tr("Sustituirlo solo aquí", "Override it only here")}
      </button>
      {!allowed && (
        <span id={reasonId} className="lz-block-hint">
          {" "}
          {tr("Se instala desde su archivo nativo tal cual: la sustitución no se aplicaría.", "It is installed from its native file as is: the override would not apply.")}
        </span>
      )}
    </p>
  );
}

/** Pestaña «Lo que se escribe»: destinos de la pieza en cada cliente y su estado. */
export function OutTab({
  out,
  literal,
  onCompare,
  onBringDisk,
  emptyText = tr("Esta pieza no escribe archivos en los clientes con este perfil.", "This piece does not write files in the clients with this profile."),
}: {
  out: ReturnType<typeof usePieceFiles>;
  literal: (op: Op) => boolean;
  onCompare: (op: Op) => void;
  onBringDisk: (op: Op) => void;
  emptyText?: string;
}) {
  const { entries, current, setCurrent, entry, disk } = out;
  if (entries.length === 0) return <p className="lz-hint" style={{ marginTop: 0 }}>{emptyText}</p>;
  const view = entry ? entryView(entry, disk) : null;
  const link = entry && entry.id.endsWith("#link");
  return (
    <>
      <ul className="lz-list lz-out">
        {entries.map((e) => (
          <li key={e.id}>
            <button type="button" aria-current={e.id === current} onClick={() => setCurrent(e.id)} title={e.path}>
              <span className="nm">
                <span className="lz-mono">{tildePath(e.path.replace(/#.*/, ""))}</span>
                <small>
                  {client[e.provider]} · {e.label}
                </small>
              </span>
              <span className={e.op === "conflict" ? "r warn" : "r"}>{entryState(e)}</span>
            </button>
          </li>
        ))}
      </ul>
      {entry && view && (
        <>
          <div className="lz-d-cap">
            <span>{view.caption}</span>
            <button type="button" className="lz-link muted" onClick={() => api.revealPath(entry.path.replace(/#.*/, "")).catch(() => undefined)}>
              {tr("Mostrar en Finder", "Show in Finder")}
            </button>
          </div>
          {entry.op === "conflict" && entry.source && (
            <div className="lz-actions" style={{ marginBottom: 8 }}>
              <button type="button" className="lz-btn line" onClick={() => onCompare(entry.source!)}>
                {tr("Comparar y decidir", "Compare and decide")}
              </button>
              {literal(entry.source) && (
                <button type="button" className="lz-link" onClick={() => onBringDisk(entry.source!)}>
                  {tr("Conservar el cambio", "Keep the change")}
                </button>
              )}
            </div>
          )}
          {view.lines ? (
            <Code lines={entry.tag || entry.op === "conflict" ? compact(view.lines, 6) : view.lines} label={tr(`${entry.label} en ${client[entry.provider]}`, `${entry.label} in ${client[entry.provider]}`)} />
          ) : (
            <p className="lz-hint">{link ? tr("Es un enlace a la carpeta del catálogo: no tiene contenido propio.", "It is a link to the catalog folder: it has no content of its own.") : tr("Sin vista previa: es una carpeta o una entrada sin contenido propio.", "No preview: it is a folder or an entry without content of its own.")}</p>
          )}
        </>
      )}
    </>
  );
}


/** Columna de bloques de instrucciones en pantalla completa: lista a la izquierda y el bloque
 * abierto a la derecha (propuesta §4.5). Cada fila abre su bloque en la misma vista. */
function InstructionsNav({ env, current }: { env: PieceEnv; current: string }) {
  const { blocks } = useInstructionBlocks(env.target, 0);
  if (!blocks || blocks.length < 2) return null;
  return (
    <>
      <h3 className="lz-gh3">{tr("Bloques en orden de carga", "Blocks in load order")}</h3>
      <ul className="lz-list" aria-label={tr("Bloques de instrucciones", "Instruction blocks")}>
        {blocks.map((b, i) => (
          <li key={b.name}>
            <button
              type="button"
              aria-current={b.name === current ? "true" : undefined}
              onClick={() => b.name !== current && env.actions.open(`instr:${b.name}`, { kind: "parent", id: "instructions", label: tr("Instrucciones", "Instructions") })}
            >
              <span>
                {i + 1}. {b.name}
              </span>
              <span className="r">{b.locked ? tr("Política · solo lectura", "Policy · read-only") : tr("Perfil", "Profile")}</span>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
