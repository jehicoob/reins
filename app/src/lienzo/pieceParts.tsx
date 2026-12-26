// Partes comunes de la vista de pieza (docs/spec/20-vista-pieza.md y la propuesta
// docs/design/proposals/2026-12-02-vista-pieza.md): tipos del marco, cabecera, notas de
// marcador con su acción, «Probar», «¿De dónde sale?», confirmación de salida y pie.

import { useEffect, useRef, useState } from "react";
import type { ReactNode, RefObject } from "react";
import { api, errorText } from "../api";
import { Elapsed } from "../components";
import type { CatalogListing, Conflict, Layer, Op, Override, PieceDoc, Plan, Problem, ProblemAction, ProblemKind, Provider, Status, VerifyReport } from "../types";
import type { EditorTab } from "../views/Editor";
import { Icon, MARK_ICON } from "./Icon";
import type { GraphModel, GraphNode } from "./graph";
import { ProblemNote } from "./Problems";
import { Menu } from "./Menus";
import type { MenuItem } from "./Menus";
import { tr } from "../i18n";

export const client: Record<Provider, string> = { claude: "Claude Code", codex: "Codex" };

/** Estado de «Probar» de una pieza (lo lleva el marco para marcar todo el lienzo). */
export type ProbeState = { phase: "running"; startedAt: number } | { phase: "done"; reports: Partial<Record<Provider, VerifyReport>> } | { phase: "error"; message: string };

/** De dónde se llegó a la vista: decide el enlace «← …» de un solo nivel (§2.1). */
export type PieceFrom = { kind: "settings"; tab: EditorTab } | { kind: "assistant" } | { kind: "apply" } | { kind: "parent"; id: string; label: string };

/** Cambios que llegan de fuera y se cargan como cambios sin guardar (D10). */
export interface PieceIncoming {
  /** Claves de la cabecera que cambian (`null` las quita). */
  patches: { key: string; value: unknown }[];
  /** Cuerpo nuevo, si cambia. */
  body: string | null;
  /** Cliente del que se trae el archivo entero («Conservar el cambio»). */
  disk?: Provider;
  /** Explicación para la nota. */
  note: string;
}

/** Lo que abre la vista: una pieza (nodo del lienzo o bloque `instr:<nombre>`) o un conflicto. */
export type InspectTarget =
  | { type: "piece"; id: string; tab?: string; from?: PieceFrom; incoming?: PieceIncoming }
  | { type: "conflict"; conflict: Conflict; resolved: boolean };

/** Acciones que la vista pide al marco (App). */
export interface PieceActions {
  ask: (node: GraphNode | null, conflict?: Conflict) => void;
  /** Abre otra pieza en la misma vista. */
  open: (id: string, from?: PieceFrom) => void;
  openSheet: (sheet: "variables" | "library" | "health" | "adopt", focus?: string) => void;
  probe: (node: GraphNode) => void;
  cancelProbe: () => void;
  toggleGroup: (id: string) => void;
  openCatalog: () => void;
  /** Abre el panel Aplicar. */
  review: () => void;
  /** Compara un destino que Reins no puede tocar; la decisión se toma ahí. */
  compare: (op: Op) => void;
  /** Ejecuta la acción de un problema (spec 24). `from` es la pieza desde la que se pide. */
  resolve: (problem: Problem, action: ProblemAction, from?: { label: string; id: string }) => void;
  /** Algo cambió en el núcleo: recargar estado y plan. `message` se anuncia en un aviso. */
  changed: (message?: string) => void;
  /** La pieza se quitó del perfil: cerrar la vista. */
  removed: (message: string) => void;
}

/** Lo que la vista expone al marco para el teclado global. */
export interface PieceHandle {
  /** `Esc` con la vista abierta (§12, D9). */
  escape: () => void;
  /** `⌘S`. */
  save: () => void;
}

/** Entorno de la vista: datos del núcleo y estado del marco. */
export interface PieceEnv {
  model: GraphModel;
  status: Status;
  plan: Plan | null;
  scope: "profile" | "policy";
  filter: Provider | "both";
  /** Perfil o `@policy` sobre el que se trabaja. */
  target: string;
  targetName: string;
  /** Clientes con el CLI instalado. */
  agents: Provider[];
  probe: ProbeState | null;
  /** Problemas detectados; `null` mientras se leen. */
  problems: Problem[] | null;
  /** Por qué no se puede pedir ayuda al asistente, si no se puede. */
  askBlocked: string | null;
  expanded: Set<string>;
  narrow: boolean;
  /** Pantalla completa en una sola columna (ventanas muy estrechas). */
  oneColumn: boolean;
  full: boolean;
  /** Por debajo de 1100 px: la vista reducida a la hoja inferior («Ver en el lienzo»). */
  sheet: boolean;
  setFull: (full: boolean) => void;
  setSheet: (sheet: boolean) => void;
  /** Salida pendiente de confirmar (cerrar, cambiar de pieza, abrir otro panel…). */
  exit: (() => void) | null;
  onExitCancel: () => void;
  actions: PieceActions;
  register: (handle: PieceHandle | null) => void;
  onDirty: (dirty: boolean) => void;
  onClose: () => void;
  back: { label: string; run: () => void } | null;
}

/** Texto de un modelo con su esfuerzo. */
export const modelText = (model?: string | null, effort?: string | null) =>
  model ? (effort ? `${model} · ${effort}` : model) : effort ? tr(`hereda · ${effort}`, `inherits · ${effort}`) : tr("hereda", "inherits");

export const layerName = (node: GraphNode) =>
  node.foreign ? tr("No gestionado", "Unmanaged") : node.origin === "corporate" ? tr("Política", "Policy") : node.origin === "personal" ? tr("Perfil", "Profile") : tr("Política y perfil", "Policy and profile");

/** Anulaciones que afectan a la pieza (lo que la política gana). */
export function overridesFor(node: GraphNode, overrides: Override[]): Override[] {
  const key = node.kind === "main" ? ["orchestrator", "delegation"] : null;
  return overrides.filter((o) => {
    const [kind, name] = o.subject.split(".");
    if (key) return key.includes(kind);
    const prefix = { agents: "agent", skills: "skill", mcp: "mcp", hooks: "hook" }[kind];
    return prefix !== undefined && `${prefix}:${name}` === node.id;
  });
}

/** Respuesta a «¿De dónde sale?» con lo que se sabe del núcleo. */
export function originText(node: GraphNode, status: Status): string[] {
  const out: string[] = [];
  if (node.origin === "corporate") out.push(tr("Lo fija la política del equipo. Tu perfil no puede cambiarlo.", "Set by the team policy. Your profile cannot change it."));
  else if (node.origin === "personal") out.push(tr("Lo define tu perfil. La política no lo fija.", "Defined by your profile. The policy does not set it."));
  else out.push(tr("Combina valores de la política y de tu perfil.", "Combines values from the policy and your profile."));
  for (const o of overridesFor(node, status.effective.overrides)) out.push(tr(`Gana la política (${o.corporate}); tu perfil pedía ${o.personal}.`, `The policy wins (${o.corporate}); your profile asked for ${o.personal}.`));
  if (node.kind === "agent" && node.data.kind === "agent") {
    const own = node.data.agent.models ?? {};
    if (!own.claude && !own.codex && !Object.keys(node.data.agent.files ?? {}).length) out.push(tr("Sin modelo propio: hereda el del agente principal en cada cliente.", "No model of its own: it inherits the main agent's in each client."));
  }
  return out;
}

/** Cabecera de la vista: enlace de vuelta, título (foco al abrir), meta y botones. */
export function PieceHead({
  env,
  title,
  meta,
  titleRef,
  menu,
  menuLabel,
}: {
  env: PieceEnv;
  title: string;
  meta: string;
  titleRef: RefObject<HTMLHeadingElement | null>;
  menu: MenuItem[];
  menuLabel: string;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const fullOn = env.full && !env.sheet;
  return (
    <div className="lz-ph">
      <div className="t">
        {env.back && (
          <button type="button" className="lz-back" onClick={env.back.run}>
            <Icon name="chev" /> {env.back.label}
          </button>
        )}
        <h2 id="pv-title" ref={titleRef} tabIndex={-1}>
          {title}
        </h2>
        <div className="meta">{meta}</div>
      </div>
      <div className="acts">
        {env.narrow ? (
          env.sheet ? (
            <button type="button" className="lz-btn line" onClick={() => env.setSheet(false)}>
              {tr("Editar", "Edit")}
            </button>
          ) : (
            <button type="button" className="lz-btn" onClick={() => env.setSheet(true)}>
              {tr("Ver en el lienzo", "View on the canvas")}
            </button>
          )
        ) : (
          <button type="button" className="lz-btn icon" aria-pressed={fullOn} aria-label={fullOn ? tr("Volver al lienzo", "Back to the canvas") : tr("Pantalla completa", "Full screen")} onClick={() => env.setFull(!env.full)}>
            <Icon name={fullOn ? "collapse" : "expand"} size={14} />
          </button>
        )}
        {menu.length > 0 && (
          <button type="button" className="lz-btn icon" aria-label={menuLabel} aria-haspopup="menu" aria-expanded={!!anchor} onClick={(e) => setAnchor(anchor ? null : e.currentTarget)}>
            <Icon name="dots" size={16} />
          </button>
        )}
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar", "Close")} onClick={env.onClose}>
          <Icon name="x" />
        </button>
      </div>
      {anchor && <Menu anchor={anchor} items={menu} label={menuLabel} align="end" onClose={() => setAnchor(null)} />}
    </div>
  );
}

/** Problemas que ya explica un marcador del lienzo. */
const MARK_KINDS: Record<string, ProblemKind[]> = {
  error: ["invalid", "prerequisite", "operation"],
  drift: ["drift", "unmanaged"],
  conflict: ["conflict"],
  "missing-env": ["missing_env"],
  "not-loaded": ["not_loaded"],
};

/** Notas de la pieza: sus problemas, con las mismas acciones que en «Clientes y avisos»
 * (spec 24, 9), y los marcadores que no son un problema. */
export function MarkNotes({ node, env, onBringDisk }: { node: GraphNode; env: PieceEnv; onBringDisk?: (provider: Provider) => void }) {
  const { status, actions } = env;
  const own = (env.problems ?? []).filter((p) => p.subjects.some((s) => s === node.id || node.children.includes(s)));
  // Con una propuesta en discusión, el lienzo puede marcar algo que aún no está guardado.
  const marks = node.marks.filter((m) => !own.some((p) => MARK_KINDS[m.kind]?.includes(p.kind)));
  const run = (problem: Problem, action: ProblemAction) => {
    if (action.do === "keep_disk" && onBringDisk) onBringDisk(action.provider);
    else actions.resolve(problem, action, { label: node.name, id: node.id });
  };
  return (
    <>
      {own.map((p) => (
        // «Abrir» la pieza que ya se está viendo no lleva a ningún sitio.
        <ProblemNote key={p.id} problem={{ ...p, actions: p.actions.filter((a) => a.do !== "open" || a.subject !== node.id) }} run={run} askBlocked={env.askBlocked} />
      ))}
      {marks.map((m, i) => {
        const conflict = m.kind === "conflict" ? env.model.conflicts.find((c) => c.subjects.includes(node.id) || node.children.some((ch) => c.subjects.includes(ch))) ?? status.conflicts.find((c) => c.subjects.includes(node.id)) : undefined;
        return (
          <div key={i} className={m.kind === "error" ? "lz-note err" : m.kind === "quarantine" ? "lz-note plain" : "lz-note warn"}>
            <Icon name={MARK_ICON[m.kind]} />
            <div className="grow">
              {conflict ? conflict.message : m.detail}
              {conflict && (
                <div className="lz-actions">
                  <button type="button" className="lz-link" disabled={!!env.askBlocked} title={env.askBlocked ?? undefined} onClick={() => actions.ask(node, conflict)}>
                    {tr("Resolver con el asistente", "Resolve with the assistant")}
                  </button>
                </div>
              )}
            </div>
          </div>
        );
      })}
      {node.proposal && (
        <div className="lz-note plain">
          <Icon name="plus" />
          <div className="grow">
            {tr("La propuesta ", "The proposal ")}{node.proposal}{tr(" cambia esta pieza. No se escribe nada hasta guardarla en el asistente.", " changes this piece. Nothing is written until you save it in the assistant.")}
            <div className="lz-actions">
              <button type="button" className="lz-link" onClick={() => actions.ask(null)}>
                {tr("Ver la propuesta", "View the proposal")}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

/** Resultado de «Probar» para la pieza abierta. */
export function ProbeBlock({ node, env }: { node: GraphNode; env: PieceEnv }) {
  const probe = env.probe;
  if (!probe) return null;
  return (
    <div className="lz-probe" role="status">
      {probe.phase === "running" ? (
        <>
          {tr("Probando en los clientes · ", "Testing in the clients · ")}<Elapsed start={probe.startedAt} /> s
          <button type="button" className="lz-link muted" onClick={env.actions.cancelProbe}>
            {tr("Cancelar", "Cancel")}
          </button>
        </>
      ) : probe.phase === "error" ? (
        <span className="lz-muted">{tr("No se pudo probar: ", "Could not test: ")}{probe.message}</span>
      ) : (
        <ProbeResult node={node} reports={probe.reports} />
      )}
    </div>
  );
}

function ProbeResult({ node, reports }: { node: GraphNode; reports: Partial<Record<Provider, VerifyReport>> }) {
  const kind = node.kind === "agent" ? "agent" : node.kind === "skill" ? "skill" : node.kind === "mcp" ? "mcp" : null;
  const lines = (Object.entries(reports) as [Provider, VerifyReport][]).map(([p, r]) => {
    if (!kind) return { ok: true, text: tr(`${client[p]}: probado en ${Math.round(r.seconds)} s.`, `${client[p]}: tested in ${Math.round(r.seconds)} s.`) };
    const item = r.items.find((i) => i.kind === kind && i.name.replace(/_/g, "-") === node.name.replace(/_/g, "-"));
    if (!item) return { ok: true, text: tr(`${client[p]}: no se instala aquí.`, `${client[p]}: not installed here.`) };
    const text = { verified: tr("Verificado: lo ve.", "Verified: it sees it."), missing: tr("No cargado: no lo ve.", "Not loaded: it does not see it."), foreign: tr("Ajeno: lo ve, Reins no lo gestiona.", "External: it sees it, Reins does not manage it."), manual: tr("Sin comprobar: hay que mirarlo a mano.", "Not checked: you need to look yourself.") }[item.outcome];
    return { ok: item.outcome !== "missing", text: `${client[p]} · ${text}${item.detail ? ` ${item.detail}` : ""}` };
  });
  return (
    <div>
      {lines.map((l, i) => (
        <div key={i} className={l.ok ? "lz-probe ok" : "lz-probe warn"} style={{ marginTop: i ? 4 : 0 }}>
          <Icon name={l.ok ? "check" : "ring"} />
          <span>{l.text}</span>
        </div>
      ))}
    </div>
  );
}

/** «¿De dónde sale?», desplegado bajo el resumen. */
export function OriginBlock({ lines }: { lines: string[] }) {
  return (
    <div className="lz-origin">
      {lines.map((t, i) => (
        <p key={i}>{t}</p>
      ))}
    </div>
  );
}

/** Confirmación en línea al salir con cambios sin guardar (§6). El foco va a «Seguir editando». */
export function ExitConfirm({ name, onKeep, onDiscard, onSave }: { name: string; onKeep: () => void; onDiscard: () => void; onSave: () => void }) {
  const keep = useRef<HTMLButtonElement>(null);
  useEffect(() => keep.current?.focus({ preventScroll: true }), []);
  return (
    <div className="lz-ask1 lz-exit" role="group" aria-label={tr("Cambios sin guardar", "Unsaved changes")}>
      <Icon name="tri" />
      <span className="q">{tr("Tienes cambios sin guardar en ", "You have unsaved changes in ")}{name}.</span>
      <button ref={keep} type="button" className="lz-btn line" onClick={onKeep}>
        {tr("Seguir editando", "Keep editing")}
      </button>
      <button type="button" className="lz-btn" onClick={onDiscard}>
        {tr("Descartar", "Discard")}
      </button>
      <button type="button" className="lz-btn primary" onClick={onSave}>
        {tr("Guardar", "Save")}
      </button>
    </div>
  );
}

/** Fila «clave · valor» de un `lz-kv`. */
export function Row({ k, v }: { k: string; v: ReactNode }) {
  return (
    <>
      <dt>{k}</dt>
      <dd>{v}</dd>
    </>
  );
}

/**
 * D10: si una propuesta del asistente (capa completa) solo cambia la descripción o las
 * instrucciones de **un** subagente que ya existe, devuelve ese cambio para cargarlo en su vista
 * como cambios sin guardar. Si toca algo más (otra pieza, modelos, el orquestador…), `null`: se
 * ajusta en Ajustes del perfil como antes.
 */
export function proposalForPiece(saved: Layer | null, proposed: Layer): { name: string; incoming: PieceIncoming } | null {
  if (!saved) return null;
  const json = (v: unknown) => JSON.stringify(v ?? null);
  const rest = (l: Layer) => ({ ...l, agents: undefined });
  if (json(rest(saved)) !== json(rest(proposed))) return null;
  const before = new Map((saved.agents ?? []).map((a) => [a.name, a]));
  const after = proposed.agents ?? [];
  if (after.length !== before.size) return null;
  const changed = after.filter((a) => json(a) !== json(before.get(a.name)));
  if (changed.length !== 1) return null;
  const next = changed[0];
  const prev = before.get(next.name);
  if (!prev) return null;
  if (json({ ...prev, description: null, instructions: null }) !== json({ ...next, description: null, instructions: null })) return null;
  const patches = prev.description !== next.description ? [{ key: "description", value: next.description }] : [];
  const body = prev.instructions !== next.instructions && !Object.keys(next.files ?? {}).length ? next.instructions : null;
  if (!patches.length && body === null) return null;
  return { name: next.name, incoming: { patches, body, note: tr("Cambios propuestos por el asistente, cargados sin guardar. Revísalos y guarda si te convencen.", "Changes proposed by the assistant, loaded but not saved. Review them and save if you agree.") } };
}

// ---------------------------------------------------------------- bloques de instrucciones

/** Bloque de instrucciones que usa el destino, en orden de carga. */
export interface InstructionBlock {
  name: string;
  doc: PieceDoc;
  /** De la política, en un perfil personal: solo lectura. */
  locked: boolean;
}

/**
 * Bloques de instrucciones que usa `target`, primero los de la política y después los del
 * perfil, cada uno en su orden de carga. Lo comparten la lista del nodo «Instrucciones» y la
 * columna de bloques de la pantalla completa.
 */
export function useInstructionBlocks(target: string, reload: number) {
  const [blocks, setBlocks] = useState<InstructionBlock[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    api
      .catalogIndex()
      .then(async (listing: CatalogListing) => {
        const names = [...(listing.corporate?.instructions ?? []), ...listing.personal.instructions].map((p) => p.name);
        const read = await Promise.all([...new Set(names)].map((n) => api.readPiece(target, "instructions", n).then((doc) => ({ name: n, doc })).catch(() => null)));
        if (cancelled) return;
        const used = read.filter((r): r is { name: string; doc: PieceDoc } => !!r && r.doc.usage !== null);
        used.sort((a, b) => Number(b.doc.source === "corporate") - Number(a.doc.source === "corporate") || (a.doc.usage?.position ?? 0) - (b.doc.usage?.position ?? 0));
        setBlocks(used.map((u) => ({ name: u.name, doc: u.doc, locked: !u.doc.editable })));
      })
      .catch((err) => !cancelled && setError(errorText(err)));
    return () => {
      cancelled = true;
    };
  }, [target, reload]);
  return { blocks, setBlocks, error, setError };
}
