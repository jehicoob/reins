// Marco «Lienzo» (DESIGN.md y docs/design/proposals/2026-12-01-shape-lienzo.md): una sola
// pantalla de fondo, el lienzo de la estructura; encima, como mucho un panel no modal
// (vista de pieza, Asistente, Aplicar o Archivos) y, para la gestión, hojas modales.
//
// Este componente es el dueño del estado de la interfaz (ámbito, filtro, selección, panel y
// hoja abiertos, posiciones del lienzo) y de la carga de datos del núcleo. La UI nunca escribe
// configuración por su cuenta: guardar y aplicar pasan por los comandos del núcleo.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { api, errorText, providerName } from "./api";
import { Assistant, AssistantBar } from "./lienzo/Assistant";
import type { AskRequest, AssistantPhase, LiveProposal } from "./lienzo/Assistant";
import { ApplyPanel } from "./lienzo/ApplyPanel";
import { Canvas } from "./lienzo/Canvas";
import type { CanvasHandle } from "./lienzo/Canvas";
import { FilesDrawer } from "./lienzo/FilesDrawer";
import type { DrawerMode } from "./lienzo/FilesDrawer";
import { Icon } from "./lienzo/Icon";
import { PieceView, pieceWidth } from "./lienzo/PieceView";
import type { InspectTarget, PieceActions, PieceEnv, PieceFrom, PieceHandle, PieceIncoming, ProbeState } from "./lienzo/PieceView";
import { proposalForPiece } from "./lienzo/pieceParts";
import { ListView } from "./lienzo/ListView";
import { CatalogPanel } from "./lienzo/CatalogPanel";
import type { DroppedPiece } from "./lienzo/CatalogPanel";
import { CommandMenu, Menu } from "./lienzo/Menus";
import { EnvSwitch } from "./lienzo/EnvSwitch";
import { envApi, envKey, shortLabel } from "./env";
import type { Environment } from "./env";
import type { Command, MenuItem } from "./lienzo/Menus";
import { RulesSheet } from "./lienzo/RulesSheet";
import { Sheet } from "./lienzo/Sheet";
import { HealthSheet, HistorySheet } from "./lienzo/Sheets";
import { CompareDrawer } from "./lienzo/Problems";
import { open as openFile } from "./dialogs";
import { autoLayout, buildModel, nodeForOp } from "./lienzo/graph";
import type { Box, GraphEdge, Positions, ProposalOverlay } from "./lienzo/graph";
import { POLICY_ID } from "./types";
import type { CatalogListing, CorporateSummary, Layer, Op, Plan, Problem, ProblemAction, ProfileSummary, ProposalAnalysis, Provider, Status, VerifyReport } from "./types";
import { Adopt } from "./views/Adopt";
import { Editor } from "./views/Editor";
import type { EditorTab, IncomingDraft } from "./views/Editor";
import { IMPORT_FOCUS, Library } from "./views/Library";
import { Profiles } from "./views/Profiles";
import { Settings } from "./views/Settings";
import { Variables } from "./views/Variables";
import { UpdateNotice, useUpdater } from "./Updater";
import { tr } from "./i18n";
import { Appearance } from "./views/Appearance";
import type { ThemePref } from "./views/Appearance";
import { windowLanguage } from "./window";

/** Vistas a las que se puede ir desde las vistas alojadas (compatibilidad con `Summary`). */
/** Tipo de pieza en «Ir a…», en lenguaje de la interfaz. */
const KIND_HINT: Record<string, string> = {
  main: tr("Agente principal", "Main agent"),
  instructions: tr("Instrucciones", "Instructions"),
  agent: tr("Subagente", "Subagent"),
  mcp: "MCP",
  group: tr("Grupo", "Group"),
  skill: "Skill",
  hook: "Hook",
  plugin: "Plugin",
};

export type View = "overview" | "profiles" | "editor" | "library" | "variables" | "changes" | "adopt" | "inventory" | "settings" | "effective" | "summary";

type Panel = "piece" | "assistant" | "apply" | "files" | "compare" | null;
type SheetId = "profiles" | "editor" | "library" | "variables" | "adopt" | "settings" | "health" | "history" | "rules" | "command" | null;

/** Lee y guarda preferencias; si el almacenamiento falla, sigue sin ellas. Son del entorno
 * actual (spec 21), salvo el tema, que es de la ventana. */
const storageKey = (key: string) => `reins.${key === "theme" ? key : envKey(key)}`;
function pref<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(storageKey(key));
    return raw === null ? fallback : (JSON.parse(raw) as T);
  } catch {
    return fallback;
  }
}
function savePref(key: string, value: unknown) {
  try {
    localStorage.setItem(storageKey(key), JSON.stringify(value));
  } catch {
    // Sin almacenamiento: la preferencia dura lo que la ventana.
  }
}

const NARROW = 1100;
/** Por debajo, el filtro de clientes pasa debajo de la barra (lienzo.css). */
const COMPACT = 720;
const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

interface AppProps {
  /** Entornos disponibles (spec 21): el selector aparece si hay más de uno. */
  environments?: Environment[];
  /** Entorno al que van las llamadas de esta interfaz. */
  env?: string;
  /** Cambiar de entorno: vuelve a montar la interfaz para el elegido. */
  onSwitchEnv?: (id: string) => void;
  /** Aviso del cambio de entorno (por ejemplo, la distribución guardada ya no existe). */
  envNotice?: string | null;
}

/** Clientes que no están en este entorno pero sí en una distribución de WSL. */
type ElsewhereClient = { provider: Provider; env: Environment };

/** «Codex está en WSL (Ubuntu)» o «Claude Code y Codex están en WSL (Ubuntu)». */
function elsewhereText(list: ElsewhereClient[]): string {
  const byEnv = new Map<string, ElsewhereClient[]>();
  for (const c of list) byEnv.set(c.env.id, [...(byEnv.get(c.env.id) ?? []), c]);
  return [...byEnv.values()]
    .map((group) => {
      const names = group.map((c) => providerName[c.provider]);
      const verb = names.length > 1 ? tr("están", "are") : tr("está", "is");
      return tr(`${names.join(" y ")} ${verb} en WSL (${shortLabel(group[0].env)})`, `${names.join(" and ")} ${verb} in WSL (${shortLabel(group[0].env)})`);
    })
    .join("; ");
}

export function App({ environments = [], env = "local", onSwitchEnv, envNotice = null }: AppProps = {}) {
  // ---------- datos del núcleo
  const [status, setStatus] = useState<Status | null>(null);
  const [plan, setPlan] = useState<Plan | null>(null);
  // El plan que no se puede calcular se dice: nunca se presenta como «sin cambios» (spec 24).
  const [planError, setPlanError] = useState<string | null>(null);
  const [problems, setProblems] = useState<Problem[] | null>(null);
  const [problemsRevision, setProblemsRevision] = useState(0);
  const [profiles, setProfiles] = useState<ProfileSummary[]>([]);
  const [policyVersion, setPolicyVersion] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  // ---------- estado de la interfaz
  const [theme, setTheme] = useState<ThemePref>(() => pref<ThemePref>("theme", "system"));
  const [scope, setScope] = useState<"profile" | "policy">("profile");
  const [filter, setFilter] = useState<Provider | "both">("both");
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [saved, setSaved] = useState<Positions>({});
  const [panel, setPanel] = useState<Panel>(null);
  const [adoptFocus, setAdoptFocus] = useState<{ item: string; op: string } | null>(null);
  const [inspect, setInspect] = useState<InspectTarget | null>(null);
  // Destino que se compara y, si se vino de una pieza, cómo volver a ella.
  const [compare, setCompare] = useState<{ problem: Problem; from: { label: string; id: string } | null } | null>(null);
  const [drawer, setDrawer] = useState<DrawerMode>({ kind: "generated", node: null });
  const [sheet, setSheet] = useState<SheetId>(null);
  const [sheetFocus, setSheetFocus] = useState<string | null>(null);
  const [editor, setEditor] = useState<{ id: string | null; tab: EditorTab; incoming: IncomingDraft | null }>({ id: null, tab: "general", incoming: null });
  const [revision, setRevision] = useState(0);
  const [layers, setLayers] = useState(false);
  const [listMode, setListMode] = useState(false);
  const [menu, setMenu] = useState<{ kind: "profile" | "more" | "corporate"; anchor: HTMLElement } | null>(null);
  // Composición (spec 19): corporativos, catálogo y panel para arrastrar piezas.
  const [corporates, setCorporates] = useState<CorporateSummary[]>([]);
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [catalog, setCatalog] = useState<CatalogListing | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  // Acción opcional del aviso (por ejemplo, pedir al asistente que ajuste las instrucciones).
  const [toastAction, setToastAction] = useState<{ label: string; run: () => void } | null>(null);
  const [scale, setScale] = useState(1);
  const [width, setWidth] = useState(window.innerWidth);
  const [verify, setVerify] = useState<Partial<Record<Provider, VerifyReport>>>({});
  const [probe, setProbe] = useState<ProbeState | null>(null);
  const probeToken = useRef(0);
  const [elsewhere, setElsewhere] = useState<ElsewhereClient[]>([]);
  const [envNoticeOpen, setEnvNoticeOpen] = useState(envNotice !== null);
  // Aplicar en curso (lo avisa el panel Aplicar): bloquea instalar una actualización.
  const [applying, setApplying] = useState(false);

  // ---------- vista de pieza (docs/spec/20-vista-pieza.md)
  // Modo recordado durante la sesión (D12): panel o pantalla completa. Por debajo de 1100 px
  // siempre se abre en pantalla completa; «Ver en el lienzo» la reduce a la hoja inferior.
  const [pieceFull, setPieceFull] = useState(false);
  const [pieceSheet, setPieceSheet] = useState(false);
  // Salida pendiente de confirmar porque hay cambios sin guardar (§2.2).
  const [exit, setExit] = useState<{ run: () => void } | null>(null);
  const pieceDirty = useRef(false);
  const pieceHandle = useRef<PieceHandle | null>(null);
  // Quién abrió la vista, para devolverle el foco al cerrar (§12).
  const pieceOpener = useRef<{ node: string | null; el: HTMLElement | null }>({ node: null, el: null });
  // Enlace «← pieza» del asistente cuando se le pide algo desde la vista.
  const [assistantBack, setAssistantBack] = useState<{ label: string; id: string } | null>(null);

  // ---------- asistente
  const [ask, setAsk] = useState<AskRequest | null>(null);
  const [phase, setPhase] = useState<{ phase: AssistantPhase; agent: Provider | null; startedAt: number | null }>({ phase: "idle", agent: null, startedAt: null });
  const [live, setLive] = useState<LiveProposal | null>(null);
  const [overlay, setOverlay] = useState<ProposalOverlay | null>(null);
  const askToken = useRef(0);
  const canvas = useRef<CanvasHandle>(null);
  const fitted = useRef(false);

  const activeId = profiles.find((p) => p.active)?.id ?? status?.active_profile?.[0] ?? null;
  const target = scope === "policy" ? POLICY_ID : activeId;
  const targetName = scope === "policy" ? `${status?.policy ?? tr("Política", "Policy")}${policyVersion ? ` v${policyVersion}` : ""}` : status?.active_profile?.[1] ?? tr("Sin perfil", "No profile");
  const agents: Provider[] = useMemo(() => (status ? status.detections.filter((d) => d.binary !== null).map((d) => d.provider) : []), [status]);
  // Agente fijado por la política: no se cambia por otro aunque falte (spec 24, 7).
  const assistantAgent = status?.effective.assistant?.agent ?? null;
  const lockedAgent = scope === "profile" && assistantAgent?.origin === "corporate" ? assistantAgent.value : null;
  const askBlocked =
    status === null
      ? null
      : agents.length === 0
        ? tr("El asistente necesita Claude Code o Codex instalado.", "The assistant needs Claude Code or Codex installed.")
        : lockedAgent && !agents.includes(lockedAgent)
          ? tr(`La política fija ${providerName[lockedAgent]} y no está instalado.`, `The policy requires ${providerName[lockedAgent]}, which is not installed.`)
          : null;
  const probes = useMemo(() => Object.values(verify), [verify]);
  const narrow = width < NARROW;
  const panelRef = useRef<Panel>(null);
  panelRef.current = panel;
  const fullPiece = panel === "piece" && (narrow ? !pieceSheet : pieceFull);

  // ---------- tema
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = theme === "system" ? (media.matches ? "dark" : "light") : theme;
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    savePref("theme", theme);
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  // ---------- carga
  const refresh = useCallback(() => {
    setRefreshing(true);
    Promise.all([api.status(), api.listProfiles(), api.getPolicy(), api.listCorporates().catch(() => [] as CorporateSummary[])])
      .then(([next, list, policy, corps]) => {
        setStatus(next);
        setProfiles(list);
        setCorporates(corps);
        setPolicyVersion(policy.layer?.meta?.version ?? null);
        setError(null);
      })
      .catch((err) => setError(errorText(err)))
      .finally(() => setRefreshing(false));
    api
      .plan()
      .then((next) => {
        setPlan(next);
        setPlanError(null);
      })
      .catch((err) => {
        setPlan(null);
        setPlanError(errorText(err));
      });
    setProblemsRevision((r) => r + 1);
  }, []);
  useEffect(refresh, [refresh]);

  // Problemas de lo que se edita: el núcleo los detecta y dice qué se puede hacer con cada uno.
  useEffect(() => {
    if (problemsRevision === 0) return;
    let cancelled = false;
    api
      .problems(target, Object.values(verify))
      .then((list) => !cancelled && setProblems(list))
      .catch((err) => {
        if (cancelled) return;
        setProblems([]);
        setError(errorText(err));
      });
    return () => {
      cancelled = true;
    };
  }, [problemsRevision, target, verify]);

  // En el entorno local, un cliente que no está aquí puede estar en una distribución de WSL:
  // se pregunta a cada una (spec 21) para decirlo en lugar de «no instalado».
  const missingKey = status && env === "local" ? status.detections.filter((d) => !d.binary).map((d) => d.provider).join(",") : "";
  useEffect(() => {
    const missing = missingKey ? (missingKey.split(",") as Provider[]) : [];
    const candidates = environments.filter((e) => e.kind === "wsl" && e.usable);
    if (!missing.length || !candidates.length) {
      setElsewhere([]);
      return;
    }
    let cancelled = false;
    (async () => {
      const found: ElsewhereClient[] = [];
      for (const candidate of candidates) {
        const clients = await envApi.clients(candidate.id).catch(() => [] as Provider[]);
        for (const p of missing) if (clients.includes(p) && !found.some((f) => f.provider === p)) found.push({ provider: p, env: candidate });
      }
      if (!cancelled) setElsewhere(found);
    })();
    return () => {
      cancelled = true;
    };
  }, [missingKey, environments]);

  // Posiciones guardadas del perfil o de la política.
  useEffect(() => {
    if (!target) return;
    api
      .getCanvas(target)
      .then((c) => setSaved(c.nodes))
      .catch(() => setSaved({}));
  }, [target]);

  // Propuesta en discusión → capa propuesta y guardada para el lienzo.
  useEffect(() => {
    if (!live || live.target !== target) {
      setOverlay(null);
      return;
    }
    let cancelled = false;
    const savedLayer: Promise<Layer | null> = live.target === POLICY_ID ? api.getPolicy().then((p) => p.layer) : api.getProfile(live.target).then((p) => p.layer);
    Promise.all([api.parseLayer(live.proposal.text, live.target), savedLayer])
      .then(([layer, savedL]) => {
        if (cancelled) return;
        setOverlay({
          layer,
          saved: savedL,
          introduced: live.analysis?.introduced ?? [],
          remaining: live.analysis?.remaining ?? [],
          resolved: live.analysis?.resolved ?? [],
        });
        // Los grupos que toca la propuesta se despliegan para enseñarla.
        setExpanded((s) => new Set([...s, ...(layer.skills?.length ? ["skills"] : []), ...(layer.hooks?.length ? ["hooks"] : [])]));
      })
      .catch(() => !cancelled && setOverlay(null));
    return () => {
      cancelled = true;
    };
  }, [live, target]);

  // ---------- modelo y disposición
  const model = useMemo(() => (status ? buildModel(status, plan, overlay, verify, filter) : null), [status, plan, overlay, verify, filter]);

  // Resumen de lo que recibe el cliente elegido en el filtro (spec 16, «Filtro»).
  const filterSummary = useMemo(() => {
    if (!model || filter === "both") return null;
    const got = model.order.map((id) => model.nodes[id]).filter((n) => n.clients.includes(filter));
    const count = (kind: string) => got.filter((n) => n.kind === kind).length;
    const events = new Set(got.flatMap((n) => (n.data.kind === "hook" ? [n.data.hook.event] : n.data.kind === "foreign-hook" ? [n.data.event] : [])));
    const parts = [
      tr(`${count("agent")} ${count("agent") === 1 ? "subagente" : "subagentes"}`, `${count("agent")} ${count("agent") === 1 ? "subagent" : "subagents"}`),
      `${count("mcp")} MCP`,
      `${count("skill")} skills`,
    ];
    if (count("plugin")) parts.push(`${count("plugin")} plugins`);
    const received = tr(`${parts.join(", ")} y hooks en ${events.size} ${events.size === 1 ? "evento" : "eventos"}`, `${parts.join(", ")} and hooks on ${events.size} ${events.size === 1 ? "event" : "events"}`);
    // Fuera de Reins: piezas instaladas sin pasar por Reins y eventos con hooks ajenos.
    const foreign = (kind: string) => got.filter((n) => n.foreign && n.kind === kind).length;
    const out = [
      foreign("agent") && tr(`${foreign("agent")} ${foreign("agent") === 1 ? "subagente" : "subagentes"}`, `${foreign("agent")} ${foreign("agent") === 1 ? "subagent" : "subagents"}`),
      foreign("mcp") && `${foreign("mcp")} MCP`,
      foreign("skill") && `${foreign("skill")} ${foreign("skill") === 1 ? "skill" : "skills"}`,
      foreign("foreign-hook") && tr(`hooks en ${foreign("foreign-hook")} ${foreign("foreign-hook") === 1 ? "evento" : "eventos"}`, `hooks on ${foreign("foreign-hook")} ${foreign("foreign-hook") === 1 ? "event" : "events"}`),
    ].filter(Boolean) as string[];
    const outText = out.length ? tr(` Fuera de Reins: ${out.length > 1 ? `${out.slice(0, -1).join(", ")} y ${out[out.length - 1]}` : out[0]}.`, ` Outside Reins: ${out.length > 1 ? `${out.slice(0, -1).join(", ")} and ${out[out.length - 1]}` : out[0]}.`) : "";
    return tr(`${providerName[filter]} recibe ${received}.${outText}`, `${providerName[filter]} receives ${received}.${outText}`);
  }, [model, filter]);
  // Sitio para la barra del asistente: centrada, sin pisar el grupo de zoom de la derecha,
  // cuyo ancho cambia («Ordenar» aparece si hay posiciones guardadas).
  const rootRef = useRef<HTMLDivElement>(null);
  const zoomRef = useRef<HTMLDivElement>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const [barRoom, setBarRoom] = useState(Number.POSITIVE_INFINITY);
  // Con la vista de pieza o «Aplicar» abiertos en panel, la barra compacta se centra en el hueco libre entre
  // «Añadir piezas» y el grupo de zoom, que se coloca a la izquierda del panel (§2.4).
  const [barCenter, setBarCenter] = useState<number | null>(null);
  useEffect(() => {
    const measure = () => {
      const width = rootRef.current?.clientWidth ?? window.innerWidth;
      const zoom = zoomRef.current?.offsetWidth ?? 0;
      setBarRoom(width - 2 * (zoom + 32));
      if ((panelRef.current === "piece" || panelRef.current === "apply") && !narrow && zoomRef.current) {
        const right = zoomRef.current.getBoundingClientRect().left - 16;
        const left = addRef.current ? addRef.current.getBoundingClientRect().right + 16 : 16;
        setBarCenter(Math.round((left + right) / 2));
      } else setBarCenter(null);
    };
    measure();
    const ro = new ResizeObserver(measure);
    if (rootRef.current) ro.observe(rootRef.current);
    if (zoomRef.current) ro.observe(zoomRef.current);
    return () => ro.disconnect();
  });

  const positions = useMemo(() => {
    if (!model) return {};
    const auto = autoLayout(model, expanded);
    const out: Positions = { ...auto };
    for (const [id, p] of Object.entries(saved)) if (out[id]) out[id] = p;
    // Los hijos siguen a su grupo si el grupo se movió y ellos no.
    for (const id of model.order) {
      const n = model.nodes[id];
      if (n.kind !== "group" || !saved[id]) continue;
      const dx = saved[id].x - auto[id].x;
      const dy = saved[id].y - auto[id].y;
      for (const c of n.children) if (!saved[c] && auto[c]) out[c] = { x: auto[c].x + dx, y: auto[c].y + dy };
    }
    return out;
  }, [model, expanded, saved]);

  const persist = useCallback(
    (next: Positions) => {
      if (!target) return;
      api.saveCanvas(target, { version: 1, nodes: next }).catch((err) => setToast(tr(`No se guardó la posición: ${errorText(err)}`, `The position was not saved: ${errorText(err)}`)));
    },
    [target],
  );

  const onMove = useCallback(
    (id: string, x: number, y: number) => {
      setSaved((prev) => {
        const next = { ...prev, [id]: { x, y } };
        persist(next);
        return next;
      });
    },
    [persist],
  );

  const orderLayout = useCallback(() => {
    setSaved({});
    if (target) api.clearCanvas(target).catch(() => undefined);
    window.setTimeout(() => canvas.current?.fit(360), 0);
  }, [target]);

  // Zona libre de paneles para encajar y asegurar visibilidad.
  const region = useCallback((): Box => {
    const W = window.innerWidth;
    const H = window.innerHeight - 48;
    const R: Box = { l: 0, t: W < COMPACT ? 52 : 0, r: W, b: H - 92 };
    if (panel === "apply") {
      if (narrow) R.b = H - Math.min(H * 0.5, 420) - 24;
      else R.r = W - 400 - 24;
    }
    if (panel === "piece") {
      if (narrow) R.b = H - Math.min(H * 0.5, 420) - 24;
      else if (!pieceFull) R.r = W - pieceWidth(W) - 24;
    }
    if (panel === "assistant") {
      if (narrow) R.b = H - Math.min(H * 0.55, 460) - 24;
      else {
        R.r = W - 560 - 36;
        R.b = H - 16;
      }
    }
    if (panel === "files" || panel === "compare") R.b = H - H * 0.55 - 20;
    if (catalogOpen) R.l = narrow ? 368 : 396;
    if (layers) R.t = 44;
    // La línea de resumen del filtro ocupa hasta dos filas bajo la barra superior.
    if (filter !== "both") R.t = layers ? 120 : 72;
    return R;
  }, [panel, narrow, layers, filter, catalogOpen, pieceFull]);

  // Al elegir un cliente se reencuadra para que la línea de resumen no tape ninguna pieza.
  useEffect(() => {
    if (filter !== "both") window.setTimeout(() => canvas.current?.fit(360), 0);
  }, [filter]);

  // Encuadre inicial cuando llegan los datos.
  useEffect(() => {
    if (!model || fitted.current) return;
    fitted.current = true;
    window.setTimeout(() => canvas.current?.fit(0), 0);
  }, [model]);

  // ---------- paneles
  /** Ejecuta `run` si la vista de pieza no tiene cambios; si los tiene, pide antes la
   * confirmación en línea («Seguir editando», «Descartar», «Guardar»). */
  const guard = useCallback((run: () => void) => {
    if (panelRef.current === "piece" && pieceDirty.current) {
      setExit({
        run: () => {
          setExit(null);
          pieceDirty.current = false;
          run();
        },
      });
    } else run();
  }, []);

  /** Cierra la vista de pieza sin preguntar y devuelve el foco a quien la abrió. */
  const closePieceNow = useCallback(() => {
    setPanel((p) => (p === "piece" ? null : p));
    setInspect(null);
    setExit(null);
    pieceDirty.current = false;
    const { node, el } = pieceOpener.current;
    window.setTimeout(() => {
      if (node && canvas.current) canvas.current.focusNode(node);
      else if (el && document.contains(el)) el.focus({ preventScroll: true });
    }, 0);
  }, []);

  const openPanel = useCallback(
    (next: Panel) => {
      const go = () => {
        if (panelRef.current === "piece" && next !== "piece") {
          setInspect(null);
          pieceDirty.current = false;
        }
        setPanel(next);
        setMenu(null);
      };
      if (panelRef.current === "piece" && next !== "piece") guard(go);
      else go();
    },
    [guard],
  );
  const closePanel = useCallback(() => {
    if (panelRef.current === "piece") guard(closePieceNow);
    else {
      setPanel(null);
      setInspect(null);
    }
  }, [guard, closePieceNow]);

  /** Abre la vista de una pieza (nodo del lienzo o bloque `instr:<nombre>`) con su pestaña y
   * el sitio del que se viene (§2.1). Con cambios sin guardar en otra pieza, pregunta antes. */
  const openPiece = useCallback(
    (id: string, opts: { tab?: string; from?: PieceFrom; incoming?: PieceIncoming; fromCanvas?: boolean } = {}) => {
      if (!model) return;
      if (panelRef.current === "piece" && inspect?.type === "piece" && inspect.id === id && !opts.incoming) return;
      guard(() => {
        const node = model.nodes[id];
        if (node?.kind === "group" && node.children.length > 0 && node.children.length <= 8) setExpanded((s) => new Set(s).add(id));
        if (panelRef.current !== "piece") pieceOpener.current = { node: opts.fromCanvas ? id : null, el: opts.fromCanvas ? null : (document.activeElement as HTMLElement | null) };
        else if (opts.fromCanvas) pieceOpener.current = { node: id, el: null };
        setInspect({ type: "piece", id, tab: opts.tab, from: opts.from, incoming: opts.incoming });
        setPanel("piece");
        setMenu(null);
        setExit(null);
        setPieceSheet(false);
        // D7: el catálogo convive con la vista solo si el lienzo libre queda ≥ 360 px.
        const W = window.innerWidth;
        if (W < NARROW || W - pieceWidth(W) - 24 - 396 < 360) setCatalogOpen(false);
        // El nodo y sus vecinos quedan a la vista en el lienzo libre (§2.4).
        const canvasId = id.startsWith("instr:") ? "instructions" : id;
        const neighbours = model.edges.filter((e) => e.kind !== "conflict" && (e.from === canvasId || e.to === canvasId)).map((e) => (e.from === canvasId ? e.to : e.from));
        window.setTimeout(() => canvas.current?.ensureVisible([canvasId, ...(node?.children ?? []), ...neighbours]), 30);
      });
    },
    [model, guard, inspect],
  );

  const select = useCallback((id: string) => openPiece(id, { fromCanvas: true }), [openPiece]);

  const onConflict = useCallback(
    (edge: GraphEdge) => {
      if (!edge.conflict) return;
      const conflict = edge.conflict;
      guard(() => {
        setInspect({ type: "conflict", conflict, resolved: !!edge.resolved });
        setPanel("piece");
        setMenu(null);
      });
    },
    [guard],
  );

  const openAssistant = useCallback(
    (request?: Omit<AskRequest, "token">) => {
      if (request) setAsk({ ...request, token: ++askToken.current });
      openPanel("assistant");
      // Mantiene a la vista la pieza o el conflicto sobre el que se pregunta.
      const ids = request?.problem?.subjects ?? request?.conflict?.subjects ?? (request?.node ? [request.node.id] : []);
      if (ids.length) window.setTimeout(() => canvas.current?.ensureVisible(ids), 30);
    },
    [openPanel],
  );

  // Catálogo: se lee al abrirlo y tras cada cambio.
  useEffect(() => {
    if (catalogOpen) api.catalogIndex().then(setCatalog).catch(() => setCatalog(null));
  }, [catalogOpen, status]);

  // Soltar una pieza del catálogo: en el agente principal se añade directamente; en un
  // subagente se abre el diálogo del asistente para decidir el objetivo y si es exclusiva.
  // Un subagente admite piezas si pertenece a lo que se está editando.
  const editableHere = useCallback((origin: string | null) => (scope === "policy" ? origin === "corporate" : origin !== "corporate"), [scope]);

  const onDropPiece = useCallback(
    async (piece: DroppedPiece, nodeId: string | null) => {
      if (!target) return;
      const toMain = nodeId === null || nodeId === "main";
      if (toMain) {
        // Un subagente cambia cómo trabaja el orquestador: siempre con diálogo (spec 19,
        // «Cuándo pregunta y cuándo no»). El resto se añade directamente salvo duplicado.
        if (piece.kind === "agent") {
          openAssistant({ connect: { ...piece, agent: null } });
          return;
        }
        try {
          const overlaps = await api.pieceOverlap(target, piece.kind, piece.name, piece.corporate);
          if (overlaps.length > 0) {
            openAssistant({ connect: { ...piece, agent: null } });
            return;
          }
          await api.editComposition(target, { op: "connect", kind: piece.kind, name: piece.name, to: null, corporate: piece.corporate });
          refresh();
          // En la política, una pieza personal se copia al catálogo del corporativo.
          const copied = target === POLICY_ID && !piece.corporate;
          showToast(copied ? tr(`«${piece.name}» copiado al catálogo corporativo y añadido al agente principal.`, `“${piece.name}” copied to the corporate catalog and added to the main agent.`) : tr(`«${piece.name}» añadido al agente principal.`, `“${piece.name}” added to the main agent.`), {
            label: tr("Pedir al asistente que ajuste las instrucciones", "Ask the assistant to adjust the instructions"),
            run: () => openAssistant({ draft: tr(`Acabo de añadir ${piece.kind === "instructions" ? "las instrucciones" : piece.kind === "skill" ? "la skill" : piece.kind === "mcp" ? "el MCP" : "el hook"} «${piece.name}» al agente principal. Revisa si las instrucciones del orquestador de esta capa deben mencionarlo o ajustarse, sin duplicar lo que ya dicen, y propón el cambio mínimo.`, `I just added ${piece.kind === "instructions" ? "the instructions" : piece.kind === "skill" ? "the skill" : piece.kind === "mcp" ? "the MCP" : "the hook"} “${piece.name}” to the main agent. Check whether this layer's orchestrator instructions should mention it or be adjusted, without repeating what they already say, and propose the smallest change.`) }),
          });
        } catch (err) {
          showToast(errorText(err));
        }
        return;
      }
      if (!nodeId.startsWith("agent:")) {
        showToast(tr("Suelta la pieza sobre el agente principal o sobre un subagente.", "Drop the piece on the main agent or on a subagent."));
        return;
      }
      // Solo se conectan piezas a subagentes de lo que se está editando: en la política, los
      // suyos; en un perfil, los personales (los corporativos los decide la política).
      const node = model?.nodes[nodeId];
      if (node && !editableHere(node.origin)) {
        showToast(
          scope === "policy"
            ? tr(`«${node.name}» es de tu perfil personal. Cambia a él para conectarle piezas.`, `“${node.name}” belongs to your personal profile. Switch to it to connect pieces.`)
            : tr(`«${node.name}» viene de la política corporativa. Cambia a ella para conectarle piezas.`, `“${node.name}” comes from the corporate policy. Switch to it to connect pieces.`),
        );
        return;
      }
      openAssistant({ connect: { ...piece, agent: nodeId.slice("agent:".length) } });
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [target, refresh, openAssistant, model, editableHere],
  );

  const openSheet = useCallback((id: SheetId, focus?: string) => {
    if (id !== "adopt") setAdoptFocus(null);
    setSheetFocus(focus ?? null);
    setSheet(id);
    setMenu(null);
  }, []);

  const showToast = useCallback((text: string, action?: { label: string; run: () => void }) => {
    setToast(text);
    setToastAction(action ?? null);
    // Con acción, el aviso dura más para dar tiempo a pulsarla.
    window.setTimeout(() => setToast((t) => (t === text ? null : t)), action ? 8000 : 2600);
  }, []);

  // ---------- actualizaciones (spec 22): nunca se instala en un momento inseguro.
  const updater = useUpdater();
  const unsafeNow = useRef({ applying: false, agent: false });
  unsafeNow.current = { applying, agent: phase.phase === "running" || probe?.phase === "running" };
  const updateBlocker = useCallback((): string | null => {
    if (unsafeNow.current.applying) return tr("Se están aplicando cambios: espera a que termine para actualizar.", "Changes are being applied: wait until that finishes to update.");
    if (pieceDirty.current) return tr("Hay cambios sin guardar en una pieza: guárdalos o descártalos para actualizar.", "A piece has unsaved changes: save or discard them to update.");
    if (unsafeNow.current.agent) return tr("Hay un agente en marcha: espera a que termine o cancélalo para actualizar.", "An agent is running: wait until it finishes or cancel it to update.");
    return null;
  }, []);
  const checkUpdates = useCallback(async () => {
    const result = await updater.checkNow();
    if (result.kind === "available") updater.setOpen(true);
    else if (result.kind === "current") showToast(result.version ? tr(`Estás al día: Reins ${result.version} es la última versión.`, `You're up to date: Reins ${result.version} is the latest version.`) : tr("Estás al día.", "You're up to date."));
    else showToast(tr(`No se pudo buscar actualizaciones. ${result.message}`, `Could not check for updates. ${result.message}`), { label: tr("Reintentar", "Try again"), run: () => void checkUpdates() });
  }, [updater, showToast]);

  const onPhase = useCallback((p: AssistantPhase, agent: Provider | null, startedAt: number | null) => setPhase({ phase: p, agent, startedAt }), []);
  const onProposal = useCallback((next: LiveProposal | null) => setLive(next), []);

  // ---------- probar
  const runProbe = useCallback(async (providers: Provider[]) => {
    const token = ++probeToken.current;
    setProbe({ phase: "running", startedAt: Date.now() });
    const reports: Partial<Record<Provider, VerifyReport>> = {};
    try {
      for (const p of providers) {
        const report = await api.verifyProvider(p);
        if (token !== probeToken.current) return;
        reports[p] = report;
        setVerify((v) => ({ ...v, [p]: report }));
      }
      setProbe({ phase: "done", reports });
    } catch (err) {
      if (token === probeToken.current) setProbe({ phase: "error", message: errorText(err) });
    }
  }, []);

  // El momento «el nodo confirma» (DESIGN.md, Movimiento) tras aplicar.
  const confirmNodes = useCallback((ids: string[]) => {
    if (reducedMotion()) return;
    for (const id of ids) {
      const ring = document.querySelector<HTMLElement>(`.lz-node[data-id="${CSS.escape(id)}"] .ring`);
      ring?.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 600, easing: "cubic-bezier(.2,.8,.2,1)" });
    }
  }, []);

  const openEditor = useCallback(
    (tab: EditorTab = "general", incoming: IncomingDraft | null = null, id: string | null = target) => {
      setEditor({ id, tab, incoming });
      openSheet("editor");
    },
    [openSheet, target],
  );
  /** «Ajustes del perfil»: cierra la vista de pieza (D8) y abre la hoja en `tab`. */
  const openSettings = useCallback(
    (tab: EditorTab = "general") =>
      guard(() => {
        if (panelRef.current === "piece") closePieceNow();
        openEditor(tab);
      }),
    [guard, closePieceNow, openEditor],
  );

  /** Ejecuta la acción de un problema. Las decisiones sobre un destino pasan siempre por la
   * comparación, que es donde se confirman (spec 24, 4.2 y 4.3). */
  const resolveProblem = (problem: Problem, action: ProblemAction, from?: { label: string; id: string }) => {
    const done = async (work: Promise<unknown>, message: string) => {
      try {
        await work;
        setRevision((r) => r + 1);
        refresh();
        showToast(message);
      } catch (err) {
        showToast(errorText(err));
      }
    };
    switch (action.do) {
      case "ask":
        setSheet(null);
        setAssistantBack(from ?? null);
        openAssistant({ problem });
        return;
      case "open":
        setSheet(null);
        openPiece(action.subject, panel === "apply" ? { from: { kind: "apply" } } : {});
        return;
      case "open_profile":
        openSettings();
        return;
      case "compare":
      case "take_over":
      case "remove_anyway":
      case "claim":
      case "forget":
        setSheet(null);
        guard(() => {
          setCompare({ problem, from: from ?? null });
          openPanel("compare");
        });
        return;
      case "keep_disk":
        setSheet(null);
        openPiece(action.subject, {
          incoming: { patches: [], body: null, disk: action.provider, note: tr(`Traído de ${providerName[action.provider]}, sin guardar. Al guardar la pieza, el cambio pasa a ser la versión de Reins.`, `Brought in from ${providerName[action.provider]}, not saved. Once you save the piece, the change becomes Reins' version.`) },
        });
        return;
      case "adopt":
        setAdoptFocus({ item: action.item, op: problem.id.slice(problem.id.indexOf(":") + 1) });
        guard(() => openSheet("adopt"));
        return;
      case "exclude_client":
        if (target)
          void done(
            api.editComposition(target, { op: "set_providers", kind: action.piece, name: action.name, providers: action.providers }),
            tr(`«${action.name}» se instala solo en ${action.providers.map((p) => providerName[p]).join(" y ")}.`, `“${action.name}” is installed only in ${action.providers.map((p) => providerName[p]).join(" and ")}.`),
          );
        return;
      case "remove_from_profile":
        if (target) void done(api.removeFromProfile(target, action.piece, action.name), tr(`«${action.name}» quitado del perfil. Sigue en el catálogo si estaba.`, `“${action.name}” removed from the profile. It stays in the catalog if it was there.`));
        return;
      case "remove_reference":
        if (target) void done(api.setInstructionsFile(target, null), tr("El perfil ya no usa ese archivo.", "The profile no longer uses that file."));
        return;
      case "choose_file":
        void openFile({ multiple: false, directory: false, filters: [{ name: "Markdown", extensions: ["md"] }] }).then((file) => {
          if (file && target) void done(api.setInstructionsFile(target, file), tr("Archivo de instrucciones cambiado.", "Instructions file changed."));
        });
        return;
      case "reveal":
        api.revealPath(action.path).catch((err) => showToast(errorText(err)));
        return;
      case "review_library":
        guard(() => openSheet("library", action.name ?? undefined));
        return;
      case "import":
        guard(() => openSheet("library", IMPORT_FOCUS));
        return;
      case "open_catalog":
        setSheet(null);
        setCatalogOpen(true);
        return;
      case "check_again":
        refresh();
        showToast(tr("Comprobando de nuevo…", "Checking again…"));
        return;
      case "copy_command":
        navigator.clipboard
          .writeText(action.command)
          .then(() => showToast(tr("Orden copiada. Pégala en Claude Code.", "Command copied. Paste it in Claude Code.")))
          .catch(() => showToast(tr(`No se pudo copiar. La orden es: ${action.command}`, `Could not copy. The command is: ${action.command}`)));
        return;
      case "open_docs":
        api.openDocs(action.url).catch((err) => showToast(errorText(err)));
        return;
      case "define_variable":
        guard(() => openSheet("variables", action.name));
        return;
      case "apply":
        setSheet(null);
        openPanel("apply");
        return;
      case "probe":
        showToast(tr(`Probando con ${providerName[action.provider]}…`, `Testing with ${providerName[action.provider]}…`));
        void runProbe([action.provider]);
    }
  };

  const pieceActions: PieceActions = {
    ask: (node, conflict) => {
      setAssistantBack(node && panelRef.current === "piece" ? { label: node.name, id: node.id } : null);
      // Un conflicto guardado es un problema del núcleo: va con su evidencia. El de una propuesta
      // sin guardar solo existe en la conversación.
      const problem = conflict && problems?.find((p) => p.kind === "conflict" && p.message === conflict.message);
      openAssistant(problem ? { problem } : { node, conflict });
    },
    open: (id, from) => openPiece(id, { from }),
    openSheet: (id, focus) => openSheet(id, focus),
    probe: (node) => runProbe(node.clients.filter((p) => agents.includes(p))),
    cancelProbe: () => {
      probeToken.current++;
      api.cancelAgent().catch(() => undefined);
      setProbe(null);
    },
    toggleGroup: (id) =>
      setExpanded((s) => {
        const n = new Set(s);
        if (n.has(id)) n.delete(id);
        else n.add(id);
        return n;
      }),
    openCatalog: () => setCatalogOpen(true),
    review: () => openPanel("apply"),
    compare: (op) => {
      const problem = problems?.find((p) => p.id.endsWith(`:${op.id}`));
      const id = nodeForOp(op);
      const node = id ? model?.nodes[id] : undefined;
      if (problem) resolveProblem(problem, { do: "compare", op: op.id, label: tr("Comparar", "Compare") }, node ? { label: node.name, id: node.id } : undefined);
    },
    resolve: (problem, action, from) => resolveProblem(problem, action, from),
    changed: (message) => {
      setRevision((r) => r + 1);
      refresh();
      if (message) showToast(message);
    },
    removed: (message) => {
      pieceDirty.current = false;
      closePieceNow();
      refresh();
      showToast(message);
    },
  };

  // ---------- teclado
  const onCanvasKey = useCallback(
    (e: ReactKeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const key = e.key.toLowerCase();
      if (key === "c") setLayers((v) => !v);
      else if (key === "l") setListMode((v) => !v);
      else if (key === "o") orderLayout();
      else return;
      e.preventDefault();
    },
    [orderLayout],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();
      if (mod && key === "k") {
        e.preventDefault();
        if (panel === "assistant") setPanel(null);
        else {
          setAssistantBack(null);
          openPanel("assistant");
        }
      } else if (mod && key === "s") {
        // ⌘S guarda la pieza abierta, salvo con una hoja modal encima (§12).
        if (panel === "piece" && !document.querySelector("dialog[open]")) {
          e.preventDefault();
          pieceHandle.current?.save();
        }
      } else if (mod && key === "p") {
        e.preventDefault();
        setSheet("command");
      } else if (mod && e.key === ",") {
        e.preventDefault();
        setSheet("settings");
      } else if (mod && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        canvas.current?.zoomBy(1.2);
      } else if (mod && e.key === "-") {
        e.preventDefault();
        canvas.current?.zoomBy(1 / 1.2);
      } else if (mod && e.key === "0") {
        e.preventDefault();
        canvas.current?.fit(360);
      } else if (!mod && key === "a" && !e.altKey && !(e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable], .lz-piece"))) {
        // A: abre o cierra el catálogo de piezas (spec 19).
        e.preventDefault();
        setCatalogOpen((v) => !v);
      } else if (e.key === "Escape" && !document.querySelector("dialog[open]")) {
        if (menu) setMenu(null);
        else if (panel === "piece") {
          if (pieceHandle.current) pieceHandle.current.escape();
          else closePanel();
        } else if (panel) closePanel();
        else if (listMode) setListMode(false);
        else if (layers) setLayers(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [menu, panel, listMode, layers, closePanel, openPanel]);

  // ---------- menús
  const profileItems: MenuItem[] = [
    { kind: "heading", label: tr("Perfiles", "Profiles") },
    ...profiles.map(
      (p): MenuItem => ({
        kind: "radio",
        label: p.name,
        checked: scope === "profile" && p.active,
        run: () =>
          guard(async () => {
            try {
              setScope("profile");
              if (!p.active) await api.activateProfile(p.id);
              refresh();
            } catch (err) {
              showToast(errorText(err));
            }
          }),
      }),
    ),
    ...(profiles.length === 0 ? [{ kind: "item", label: tr("Crear un perfil…", "Create a profile…"), run: () => openSheet("profiles") } as MenuItem] : []),
    ...(status?.policy
      ? [{ kind: "separator" } as MenuItem, { kind: "radio", label: `${status.policy}${policyVersion ? ` · v${policyVersion}` : ""}`, hint: tr("política", "policy"), checked: scope === "policy", run: () => guard(() => setScope("policy")) } as MenuItem]
      : []),
    { kind: "separator" },
    { kind: "item", label: tr("Ajustes del perfil", "Profile settings"), disabled: !target, run: () => openSettings() },
    { kind: "item", label: tr("Gestionar perfiles…", "Manage profiles…"), run: () => openSheet("profiles") },
  ];
  const activeCorporate = corporates.find((c) => c.active) ?? null;
  const corporateItems: MenuItem[] = [
    { kind: "heading", label: tr("Corporativo activo", "Active corporate profile") },
    ...corporates.map(
      (c): MenuItem => ({
        kind: "radio",
        label: c.name,
        hint: c.version ? `v${c.version}` : undefined,
        checked: c.active,
        run: async () => {
          try {
            if (!c.active) await api.activateCorporate(c.id);
            refresh();
          } catch (err) {
            showToast(errorText(err));
          }
        },
      }),
    ),
    {
      kind: "radio",
      label: tr("Ninguno", "None"),
      checked: !activeCorporate,
      run: async () => {
        try {
          await api.activateCorporate(null);
          if (scope === "policy") setScope("profile");
          refresh();
        } catch (err) {
          showToast(errorText(err));
        }
      },
    },
    { kind: "separator" },
    { kind: "item", label: tr("Editar el corporativo", "Edit the corporate profile"), disabled: !activeCorporate, run: () => guard(() => setScope("policy")) },
    { kind: "item", label: tr("Gestionar perfiles y corporativos…", "Manage profiles and corporate profiles…"), run: () => openSheet("profiles") },
  ];
  const moreItems: MenuItem[] = [
    {
      kind: "item",
      label: tr("Archivos", "Files"),
      run: () => {
        setDrawer({ kind: "generated", node: null });
        openPanel("files");
      },
    },
    { kind: "item", label: tr("Ajustes del perfil", "Profile settings"), disabled: !target, run: () => openSettings() },
    { kind: "item", label: tr("Biblioteca", "Library"), hint: status?.library.quarantine ? tr(`${status.library.quarantine} en cuarentena`, `${status.library.quarantine} in quarantine`) : undefined, run: () => openSheet("library") },
    { kind: "item", label: "Variables", hint: status?.env.missing.length ? tr(`${status.env.missing.length} faltan`, `${status.env.missing.length} missing`) : undefined, run: () => openSheet("variables") },
    { kind: "item", label: tr("Adopción", "Adoption"), run: () => openSheet("adopt") },
    { kind: "item", label: tr("Historial", "History"), run: () => openSheet("history") },
    { kind: "item", label: tr("Reglas del asistente", "Assistant rules"), disabled: !target, run: () => openSheet("rules") },
    { kind: "item", label: tr("Clientes y avisos", "Clients and warnings"), run: () => openSheet("health") },
    { kind: "item", label: tr("Ajustes", "Settings"), hint: "⌘,", run: () => openSheet("settings") },
    { kind: "item", label: tr("Buscar actualizaciones", "Check for updates"), disabled: updater.state.kind === "checking", run: () => void checkUpdates() },
    { kind: "separator" },
    { kind: "checkbox", label: tr("Capas", "Layers"), hint: "C", checked: layers, run: () => setLayers((v) => !v) },
    { kind: "checkbox", label: tr("Ver como lista", "View as list"), hint: "L", checked: listMode, run: () => setListMode((v) => !v) },
    { kind: "item", label: tr("Ordenar", "Arrange"), hint: "O", run: orderLayout },
  ];

  const commands: Command[] = [
    ...(model ? model.order.filter((id) => model.nodes[id].kind !== "foreign-hook").map((id): Command => ({ group: "pieces", label: model.nodes[id].name, hint: KIND_HINT[model.nodes[id].kind] ?? "", run: () => select(id) })) : []),
    { group: "screens", label: tr("Biblioteca", "Library"), run: () => openSheet("library") },
    { group: "screens", label: "Variables", run: () => openSheet("variables") },
    { group: "screens", label: tr("Perfiles y política", "Profiles and policy"), run: () => openSheet("profiles") },
    { group: "screens", label: tr("Ajustes del perfil", "Profile settings"), hint: tr("Editor del perfil", "Profile editor"), run: () => openSettings() },
    { group: "screens", label: tr("Reglas del asistente", "Assistant rules"), run: () => openSheet("rules") },
    { group: "screens", label: tr("Historial", "History"), run: () => openSheet("history") },
    { group: "screens", label: tr("Clientes y avisos", "Clients and warnings"), run: () => openSheet("health") },
    { group: "screens", label: tr("Adopción", "Adoption"), run: () => openSheet("adopt") },
    { group: "screens", label: tr("Ajustes", "Settings"), hint: "⌘,", run: () => openSheet("settings") },
    { group: "actions", label: tr("Revisar y aplicar cambios", "Review and apply changes"), run: () => openPanel("apply") },
    { group: "actions", label: tr("Buscar actualizaciones", "Check for updates"), run: () => void checkUpdates() },
    {
      group: "actions",
      label: tr("Archivos que escribe Reins", "Files Reins writes"),
      run: () => {
        setDrawer({ kind: "generated", node: null });
        openPanel("files");
      },
    },
    ...agents.map((p): Command => ({ group: "actions", label: tr(`Probar con ${providerName[p]}`, `Test with ${providerName[p]}`), run: () => runProbe([p]) })),
    { group: "actions", label: tr("Volver a detectar los clientes", "Detect clients again"), run: refresh },
    { group: "actions", label: tr("Ordenar el lienzo", "Arrange the canvas"), hint: "O", run: orderLayout },
    { group: "actions", label: layers ? tr("Ocultar capas", "Hide layers") : tr("Ver capas", "Show layers"), hint: "C", run: () => setLayers((v) => !v) },
    { group: "actions", label: listMode ? tr("Ver como lienzo", "View as canvas") : tr("Ver como lista", "View as list"), hint: "L", run: () => setListMode((v) => !v) },
  ];

  // ---------- cálculos de la barra superior
  const pending = plan ? plan.ops.filter((o) => o.op !== "unchanged" && o.op !== "conflict").length : 0;
  const drift = plan ? plan.ops.filter((o) => o.op === "conflict").length : 0;
  // Un cambio externo ya se cuenta en «Aplicar»; aquí, el resto de lo que impide aplicar.
  const errorCount = (problems ?? []).filter((p) => p.level === "error" && p.kind !== "drift" && p.kind !== "unmanaged").length || (planError ? 1 : 0);
  // Mismo criterio que el núcleo (spec 01): un cliente cuenta si tiene ejecutable o carpeta.
  const noClients = status ? status.detections.every((d) => !d.binary && !d.config_dir_exists) : false;
  const attention = errorCount + (noClients ? 1 : 0);
  const onlyMain = model ? model.order.length <= 1 : false;
  const proposalFocus = useMemo(() => {
    if (!model || !overlay || panel !== "assistant") return null;
    const ids = new Set<string>(["main"]);
    for (const n of Object.values(model.nodes)) {
      if (!n.proposal) continue;
      ids.add(n.id);
      if (n.parent) ids.add(n.parent);
    }
    for (const c of [...overlay.introduced, ...overlay.remaining, ...overlay.resolved]) c.subjects.forEach((s) => ids.add(s));
    return ids.size > 1 ? ids : null;
  }, [model, overlay, panel]);

  // Cuando llega (o cambia) una propuesta, se encuadran las piezas que toca, fuera del panel.
  const proposalKey = proposalFocus ? [...proposalFocus].sort().join(",") : "";
  useEffect(() => {
    if (!proposalKey) return;
    const t = window.setTimeout(() => canvas.current?.ensureVisible(proposalKey.split(","), 420), 60);
    return () => window.clearTimeout(t);
  }, [proposalKey]);

  // Al cambiar el tamaño de la ventana (o pasar a panel inferior), la pieza abierta sigue a la vista.
  const inspectedId = panel === "piece" && inspect?.type === "piece" ? (inspect.id.startsWith("instr:") ? "instructions" : inspect.id) : null;
  useEffect(() => {
    if (!inspectedId) return;
    const t = window.setTimeout(() => canvas.current?.ensureVisible([inspectedId], 240), 150);
    return () => window.clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [width, pieceFull, pieceSheet]);

  // Cambiar de perfil o de ámbito cierra la vista (con cambios, ya se confirmó antes).
  const lastTarget = useRef(target);
  useEffect(() => {
    if (lastTarget.current === target) return;
    lastTarget.current = target;
    if (panelRef.current === "piece") closePieceNow();
  }, [target, closePieceNow]);

  // Entorno de la vista de pieza.
  const back = (() => {
    if (inspect?.type !== "piece" || !inspect.from) return null;
    const from = inspect.from;
    if (from.kind === "settings") return { label: tr("Ajustes del perfil", "Profile settings"), run: () => openSettings(from.tab) };
    if (from.kind === "assistant") return { label: tr("Asistente", "Assistant"), run: () => openPanel("assistant") };
    if (from.kind === "apply") return { label: tr("Aplicar", "Apply"), run: () => openPanel("apply") };
    return { label: from.label, run: () => openPiece(from.id) };
  })();
  const pieceEnv: PieceEnv | null =
    model && status && target
      ? {
          model,
          status,
          plan,
          scope,
          filter,
          target,
          targetName,
          agents,
          probe,
          problems,
          askBlocked,
          expanded,
          narrow,
          oneColumn: width < 960,
          full: narrow ? !pieceSheet : pieceFull,
          sheet: narrow && pieceSheet,
          setFull: setPieceFull,
          setSheet: setPieceSheet,
          exit: exit?.run ?? null,
          onExitCancel: () => setExit(null),
          actions: pieceActions,
          register: (h) => {
            pieceHandle.current = h;
          },
          onDirty: (d) => {
            pieceDirty.current = d;
          },
          onClose: closePanel,
          back,
        }
      : null;
  const selectedNode =
    panel === "piece" && inspect?.type === "piece" && model ? (inspect.id.startsWith("instr:") ? "instructions" : model.nodes[inspect.id] ? inspect.id : null) : null;
  const pieceOpen = panel === "piece";
  // Ancho del panel de la derecha que el zoom y la barra del asistente deben esquivar.
  const sideWidth = narrow ? null : pieceOpen ? pieceWidth(width) : panel === "apply" ? 400 : null;
  const controlsAway = panel === "assistant" || panel === "files" || panel === "compare" || (narrow && (pieceOpen || panel === "apply"));

  const layerSummary = status ? status.effective.overrides.length : 0;
  const clientsAvailable = status?.providers ?? [];

  return (
    <div className="lz" ref={rootRef}>
      <header className="lz-top">
        <div className="lz-top-left">
          <span className="lz-brand">Reins</span>
          {onSwitchEnv && <EnvSwitch environments={environments} current={env} onChoose={(id) => guard(() => onSwitchEnv(id))} />}
          <button type="button" className="lz-btn" aria-haspopup="menu" aria-expanded={menu?.kind === "profile"} onClick={(e) => setMenu(menu?.kind === "profile" ? null : { kind: "profile", anchor: e.currentTarget })}>
            {scope === "policy" ? (
              <>
                <span className="lz-name">{status?.policy ?? tr("Política", "Policy")}</span>
                {policyVersion && <span className="lz-ver">v{policyVersion}</span>}
              </>
            ) : (
              <span className="lz-name">{status?.active_profile?.[1] ?? tr("Sin perfil", "No profile")}</span>
            )}
            <Icon name="chev" />
          </button>
          <button type="button" className="lz-btn" aria-haspopup="menu" aria-expanded={menu?.kind === "corporate"} aria-label={tr("Corporativo activo", "Active corporate profile")} onClick={(e) => setMenu(menu?.kind === "corporate" ? null : { kind: "corporate", anchor: e.currentTarget })}>
            <span className="lz-muted">+</span> <span className="lz-name">{activeCorporate ? activeCorporate.name : tr("Sin corporativo", "No corporate profile")}</span>
            <Icon name="chev" />
          </button>
        </div>
        <div>
          {clientsAvailable.length > 1 && (
            <div className="lz-seg" role="group" aria-label={tr("Filtrar por cliente", "Filter by client")}>
              {(["both", "claude", "codex"] as const).map((f) => (
                <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>
                  {f === "both" ? tr("Ambos", "Both") : providerName[f]}
                </button>
              ))}
            </div>
          )}
        </div>
        <div className="lz-top-right">
          <UpdateNotice updater={updater} blocker={updateBlocker} />
          {attention > 0 && (
            <button type="button" className="lz-btn lz-attention" onClick={() => openSheet("health")} aria-label={tr(`Avisos: ${attention}`, `Warnings: ${attention}`)}>
              <Icon name="tri" />
              <span className="long">{noClients ? tr("Sin clientes", "No clients") : `${errorCount} ${errorCount === 1 ? "error" : tr("errores", "errors")}`}</span>
            </button>
          )}
          {(pending > 0 || drift > 0) && scope === "profile" && (
            <button type="button" className="lz-btn primary" onClick={() => openPanel("apply")}>
              {pending > 0 ? tr(`Aplicar ${pending} ${pending === 1 ? "cambio" : "cambios"}`, `Apply ${pending} ${pending === 1 ? "change" : "changes"}`) : tr("Revisar cambios", "Review changes")}
            </button>
          )}
          <button type="button" className="lz-btn icon" aria-label={tr("Más", "More")} aria-haspopup="menu" aria-expanded={menu?.kind === "more"} onClick={(e) => setMenu(menu?.kind === "more" ? null : { kind: "more", anchor: e.currentTarget })}>
            <Icon name="dots" size={16} />
          </button>
        </div>
      </header>

      {error && !status && (
        <div className="lz-center">
          <h2>{tr("No se pudo leer tu configuración", "Could not read your configuration")}</h2>
          <p>{error}</p>
          <div className="lz-actions">
            <button type="button" className="lz-btn primary" onClick={refresh}>
              {tr("Reintentar", "Try again")}
            </button>
          </div>
        </div>
      )}
      {!status && !error && (
        <div className="lz-center" role="status">
          <p>{tr("Leyendo tu configuración…", "Reading your configuration…")}</p>
        </div>
      )}
      {error && status && (
        <div className="lz-banner err" role="alert">
          {tr("No se pudo actualizar: ", "Could not refresh: ")}{error}
          <button type="button" className="lz-link" onClick={refresh}>
            {tr("Reintentar", "Try again")}
          </button>
        </div>
      )}
      {status && elsewhere.length > 0 && !error && onSwitchEnv && (
        <div className="lz-banner" role="status">
          {elsewhereText(elsewhere)}{tr(": cámbiate a ese entorno para gestionarlo.", ": switch to that environment to manage it.")}
          <button type="button" className="lz-link" onClick={() => guard(() => onSwitchEnv(elsewhere[0].env.id))}>
            {tr("Cambiar a ", "Switch to ")}{shortLabel(elsewhere[0].env)}
          </button>
        </div>
      )}
      {envNoticeOpen && envNotice && !(status && (noClients || elsewhere.length > 0)) && (
        <div className="lz-banner" role="status">
          {envNotice}
          <button type="button" className="lz-btn icon" aria-label={tr("Cerrar aviso", "Close notice")} onClick={() => setEnvNoticeOpen(false)}>
            <Icon name="x" />
          </button>
        </div>
      )}
      {status && noClients && elsewhere.length === 0 && !error && (
        <div className="lz-banner">
          {tr("No se detecta Claude Code ni Codex. Puedes preparar tu perfil; aplicar necesita al menos uno.", "Neither Claude Code nor Codex was detected. You can prepare your profile; applying needs at least one.")}
          <button type="button" className="lz-link" onClick={refresh}>
            {tr("Volver a detectar", "Detect again")}
          </button>
        </div>
      )}
      {planError && status && !error && (
        <div className="lz-banner err" role="alert">
          {tr("No se pudieron calcular los cambios: ", "Could not work out the changes: ")}{planError}
          <button type="button" className="lz-link" onClick={() => openSheet("health")}>
            {tr("Ver el problema", "View the problem")}
          </button>
        </div>
      )}
      {filterSummary && (
        <div className={(layers && scope === "profile" && !listMode) || (status && (noClients || elsewhere.length > 0) && !error) ? "lz-layerbar lz-filterbar low" : "lz-layerbar lz-filterbar"} role="status">
          {filterSummary}
          <button type="button" className="lz-btn icon" aria-label={tr("Ver los dos clientes", "View both clients")} onClick={() => setFilter("both")}>
            <Icon name="x" />
          </button>
        </div>
      )}
      {layers && scope === "profile" && !listMode && (
        <div className="lz-layerbar" role="status">
          {layerSummary > 0 ? tr(`La política gana en ${layerSummary} ${layerSummary === 1 ? "valor" : "valores"}.`, `The policy wins in ${layerSummary} ${layerSummary === 1 ? "value" : "values"}.`) : tr("La política no anula ningún valor de tu perfil.", "The policy does not override any value in your profile.")}
          <button type="button" className="lz-btn icon" aria-label={tr("Cerrar capas", "Close layers")} onClick={() => setLayers(false)}>
            <Icon name="x" />
          </button>
        </div>
      )}

      {model && status && (
        <>
          {onlyMain && !overlay ? (
            <div className="lz-center">
              <h2>{tr("Tu harness está vacío", "Your harness is empty")}</h2>
              <p>{tr("Reins puede leer lo que ya tienes en Claude Code y Codex y repartirlo entre tu perfil y la política, sin reescribir nada. También puedes empezar pidiéndoselo al asistente.", "Reins can read what you already have in Claude Code and Codex and split it between your profile and the policy, without rewriting anything. You can also start by asking the assistant.")}</p>
              <div className="lz-actions">
                <button type="button" className="lz-btn primary" onClick={() => openSheet("adopt")}>
                  {tr("Adoptar mi configuración actual", "Adopt my current configuration")}
                </button>
                <button type="button" className="lz-btn line" onClick={() => openAssistant()}>
                  {tr("Empezar con el asistente", "Start with the assistant")}
                </button>
              </div>
            </div>
          ) : listMode ? (
            <div inert={fullPiece} style={fullPiece ? { visibility: "hidden" } : undefined}>
              <ListView model={model} scope={scope} filter={filter} onInspect={select} onKey={onCanvasKey} />
            </div>
          ) : (
            <Canvas
              ref={canvas}
              model={model}
              positions={positions}
              expanded={expanded}
              selected={selectedNode}
              hidden={fullPiece}
              filter={filter}
              scope={scope}
              layers={layers}
              focusSet={proposalFocus}
              region={region}
              onSelect={select}
              onMove={onMove}
              onConflict={onConflict}
              onScale={setScale}
              onKey={onCanvasKey}
            />
          )}

          {listMode && !onlyMain && !fullPiece && (
            <div className={controlsAway ? "lz-zoom away" : "lz-zoom"} style={sideWidth !== null ? { right: sideWidth + 28 } : undefined}>
              <button type="button" className="lz-btn solo" onClick={() => setListMode(false)}>
                {tr("Ver como lienzo", "View as canvas")}
              </button>
            </div>
          )}
          {!listMode && !onlyMain && !fullPiece && (
            <div
              ref={zoomRef}
              className={controlsAway ? "lz-zoom away" : "lz-zoom"}
              style={sideWidth !== null ? { right: sideWidth + 28 } : undefined}
            >
              <div className="lz-zgroup" role="group" aria-label="Zoom">
                <button type="button" className="lz-btn" aria-label={tr("Alejar", "Zoom out")} onClick={() => canvas.current?.zoomBy(1 / 1.2)}>
                  −
                </button>
                <button type="button" className="lz-btn pct" aria-label={tr("Encajar todo", "Fit everything")} onClick={() => canvas.current?.fit(360)}>
                  {Math.round(scale * 100)}{tr(" %", "%")}
                </button>
                <button type="button" className="lz-btn" aria-label={tr("Acercar", "Zoom in")} onClick={() => canvas.current?.zoomBy(1.2)}>
                  +
                </button>
              </div>
              {Object.keys(saved).length > 0 && (
                <button type="button" className="lz-btn solo" onClick={orderLayout}>
                  {tr("Ordenar", "Arrange")}
                </button>
              )}
              <button type="button" className="lz-btn solo" onClick={() => setListMode(true)}>
                {tr("Ver como lista", "View as list")}
              </button>
            </div>
          )}

          <AssistantBar
            phase={phase.phase}
            agent={phase.agent}
            startedAt={phase.startedAt}
            scope={scope}
            room={barRoom}
            center={sideWidth !== null && barCenter !== null ? barCenter : undefined}
            away={controlsAway || fullPiece}
            onOpen={() => {
              setAssistantBack(null);
              openAssistant();
            }}
          />

          <Assistant
            open={panel === "assistant"}
            target={target}
            targetName={targetName}
            agents={agents}
            defaultAgent={assistantAgent?.value ?? null}
            lockedAgent={lockedAgent}
            askBlocked={askBlocked}
            problems={problems}
            probes={probes}
            onResolve={(problem, action) => resolveProblem(problem, action)}
            onRecheck={refresh}
            defaultWeb={status.effective.assistant?.web?.value ?? false}
            ask={ask}
            narrow={narrow}
            onOpen={() => openAssistant()}
            back={assistantBack && model.nodes[assistantBack.id] ? { label: assistantBack.label, run: () => openPiece(assistantBack.id) } : null}
            onOpenPiece={(id) => openPiece(id, { from: { kind: "assistant" } })}
            hasPiece={(id) => !!model.nodes[id]}
            onClose={() => setPanel((p) => (p === "assistant" ? null : p))}
            onPhase={onPhase}
            onProposal={onProposal}
            onSaved={() => {
              setRevision((r) => r + 1);
              refresh();
              showToast(tr("Guardado en Reins. Revisa y aplica cuando quieras.", "Saved in Reins. Review and apply whenever you want."));
            }}
            onAdjust={async (id, text) => {
              try {
                const layer = await api.parseLayer(text, id);
                // D10: si la propuesta solo cambia el texto de un subagente, se abre su vista con
                // el cambio cargado sin guardar; si toca más cosas, Ajustes del perfil como antes.
                const savedLayer = id === POLICY_ID ? (await api.getPolicy()).layer : (await api.getProfile(id)).layer;
                const single = id === target ? proposalForPiece(savedLayer, layer) : null;
                if (single && model.nodes[`agent:${single.name}`]) {
                  openPiece(`agent:${single.name}`, { incoming: single.incoming, from: { kind: "assistant" } });
                  return;
                }
                openEditor("general", { id, layer, token: Date.now() }, id);
              } catch (err) {
                showToast(errorText(err));
              }
            }}
            onFiles={(analysis: ProposalAnalysis) => {
              setDrawer({ kind: "proposal", files: analysis.files });
              openPanel("files");
            }}
            onReview={() => openPanel("apply")}
            pendingChanges={pending}
            onRules={() => openSheet("rules")}
            onOpenLibrary={() => openSheet("library")}
          />

          {panel === "piece" && inspect && pieceEnv && <PieceView target={inspect} env={pieceEnv} />}
          {panel === "apply" && (
            <ApplyPanel
              plan={plan}
              problems={problems}
              planError={planError}
              onResolve={(problem, action) => resolveProblem(problem, action)}
              askBlocked={askBlocked}
              scopeLabel={targetName}
              onApplied={(ids) => {
                refresh();
                const nodes = [
                  ...new Set(
                    ids
                      .map((id) => plan?.ops.find((o) => o.id === id))
                      .filter((o): o is Op => !!o)
                      .map(nodeForOp)
                      .filter((n): n is string => !!n),
                  ),
                ];
                window.setTimeout(() => confirmNodes(nodes), 400);
              }}
              onHistory={() => openSheet("history")}
              onRunningChange={setApplying}
              onOpenPiece={(node) => openPiece(node, { tab: "out", from: { kind: "apply" } })}
              onClose={closePanel}
            />
          )}
          {panel === "files" && (
            <FilesDrawer
              mode={drawer}
              plan={plan}
              onClose={closePanel}
            />
          )}
          {panel === "compare" && compare && (
            <CompareDrawer
              problem={compare.problem}
              askBlocked={askBlocked}
              back={compare.from && model.nodes[compare.from.id] ? { label: compare.from.label, run: () => openPiece(compare.from!.id) } : null}
              run={(problem, action) => resolveProblem(problem, action, compare.from ?? undefined)}
              onDone={(message) => {
                closePanel();
                refresh();
                showToast(message);
              }}
              onClose={closePanel}
            />
          )}
        </>
      )}

      {menu && (
        <Menu
          anchor={menu.anchor}
          items={menu.kind === "profile" ? profileItems : menu.kind === "corporate" ? corporateItems : moreItems}
          label={menu.kind === "profile" ? tr("Perfil", "Profile") : menu.kind === "corporate" ? tr("Corporativo", "Corporate") : tr("Más", "More")}
          align={menu.kind === "more" ? "end" : "start"}
          onClose={() => setMenu(null)}
        />
      )}
      {catalogOpen && model && (
        <CatalogPanel
          listing={catalog}
          agents={Object.values(model.nodes)
            .filter((n) => n.kind === "agent" && editableHere(n.origin))
            .map((n) => n.id.slice("agent:".length))}
          narrow={narrow}
          onDrop={onDropPiece}
          onClose={() => setCatalogOpen(false)}
        />
      )}
      {!catalogOpen && model && status && !listMode && !fullPiece && !(pieceOpen && narrow) && (
        <button ref={addRef} type="button" className="lz-btn lz-addbtn" aria-keyshortcuts="A" onClick={() => setCatalogOpen(true)}>
          <Icon name="plus" />{tr(" Añadir piezas", " Add pieces")}
        </button>
      )}
      {toast && (
        <div className="lz-toast" role="status">
          {toast}
          {toastAction && (
            <button
              type="button"
              className="lz-link"
              style={{ marginLeft: 10 }}
              onClick={() => {
                toastAction.run();
                setToast(null);
                setToastAction(null);
              }}
            >
              {toastAction.label}
            </button>
          )}
        </div>
      )}

      {sheet === "command" && <CommandMenu commands={commands} onClose={() => setSheet(null)} />}
      {sheet === "profiles" && (
        <Sheet title={tr("Perfiles y política", "Profiles and policy")} size="list" onClose={() => setSheet(null)}>
          <Profiles onChanged={refresh} onEdit={(id) => openEditor("general", null, id)} />
        </Sheet>
      )}
      {sheet === "editor" && (
        <Sheet title={tr("Ajustes del perfil", "Profile settings")} meta={targetName} size="editor" onClose={() => setSheet(null)}>
          <Editor
            key={`${editor.id}-${editor.tab}-${editor.incoming?.token ?? 0}`}
            initialId={editor.id}
            initialTab={editor.tab}
            incoming={editor.incoming}
            externalRevision={revision}
            onContext={() => undefined}
            onChanged={refresh}
            onImportSkill={() => setSheet("library")}
            onOpenPiece={(node, tab) => {
              setSheet(null);
              // Tras cerrar la hoja (y devolver el foco), se abre la vista con «← Ajustes del perfil» (D8).
              window.setTimeout(() => openPiece(node, { from: { kind: "settings", tab } }), 0);
            }}
            onAddPiece={() => {
              setSheet(null);
              setCatalogOpen(true);
            }}
          />
        </Sheet>
      )}
      {sheet === "library" && (
        <Sheet title={tr("Biblioteca", "Library")} meta={status?.library.quarantine ? tr(`${status.library.quarantine} en cuarentena`, `${status.library.quarantine} in quarantine`) : undefined} size="list" onClose={() => setSheet(null)}>
          <Library key={sheetFocus ?? ""} attachTo={null} agents={agents} focus={sheetFocus} onChanged={refresh} />
        </Sheet>
      )}
      {sheet === "variables" && (
        <Sheet title={tr("Variables de entorno", "Environment variables")} meta={sheetFocus ? tr(`Falta ${sheetFocus}`, `${sheetFocus} is missing`) : undefined} size="list" onClose={() => setSheet(null)}>
          <Variables focus={sheetFocus} onChanged={refresh} />
        </Sheet>
      )}
      {sheet === "adopt" && (
        <Sheet title={tr("Adoptar la configuración actual", "Adopt the current configuration")} size="list" onClose={() => setSheet(null)}>
          <Adopt
            focus={adoptFocus}
            onDone={() => {
              refresh();
              setSheet(null);
              fitted.current = false;
            }}
          />
        </Sheet>
      )}
      {sheet === "settings" && (
        <Sheet title={tr("Ajustes", "Settings")} onClose={() => setSheet(null)}>
          <Appearance
            theme={theme}
            onTheme={setTheme}
            onLanguage={(language) => {
              setSheet(null);
              guard(() =>
                windowLanguage
                  .set(language)
                  .then(() => window.location.reload())
                  .catch((err) => setError(errorText(err))),
              );
            }}
          />
          <Settings agents={agents} />
        </Sheet>
      )}
      {sheet === "health" && status && (
        <HealthSheet
          status={status}
          problems={problems}
          onResolve={(problem, action) => resolveProblem(problem, action)}
          askBlocked={askBlocked}
          refreshing={refreshing}
          verify={verify}
          onRefresh={refresh}
          onProbe={async (p) => {
            const report = await api.verifyProvider(p);
            setVerify((v) => ({ ...v, [p]: report }));
          }}
          onClose={() => setSheet(null)}
        />
      )}
      {sheet === "history" && <HistorySheet onChanged={refresh} onClose={() => setSheet(null)} />}
      {sheet === "rules" && status && target && <RulesSheet target={target} targetName={targetName} effective={status.effective.assistant} agents={agents} onSaved={refresh} onClose={() => setSheet(null)} />}
    </div>
  );
}
