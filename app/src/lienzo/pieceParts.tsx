// Partes comunes de la vista de pieza (docs/spec/20-vista-pieza.md y la propuesta
// docs/design/proposals/2026-12-02-vista-pieza.md): tipos del marco, cabecera, notas de
// marcador con su acción, «Probar», «¿De dónde sale?», confirmación de salida y pie.

import { useEffect, useRef, useState } from "react";
import type { ReactNode, RefObject } from "react";
import { api, errorText } from "../api";
import type { CatalogListing, Conflict, Layer, Op, Override, PieceDoc, Plan, Provider, Status, VerifyReport } from "../types";
import type { EditorTab } from "../views/Editor";
import { Icon, MARK_ICON } from "./Icon";
import type { GraphModel, GraphNode } from "./graph";
import { nodeForOp } from "./graph";
import { Menu } from "./Menus";
import type { MenuItem } from "./Menus";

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
  takeOver: (op: Op) => void;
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
  model ? (effort ? `${model} · ${effort}` : model) : effort ? `hereda · ${effort}` : "hereda";

export const layerName = (node: GraphNode) =>
  node.foreign ? "No gestionado" : node.origin === "corporate" ? "Política" : node.origin === "personal" ? "Perfil" : "Política y perfil";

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
  if (node.origin === "corporate") out.push("Lo fija la política del equipo. Tu perfil no puede cambiarlo.");
  else if (node.origin === "personal") out.push("Lo define tu perfil. La política no lo fija.");
  else out.push("Combina valores de la política y de tu perfil.");
  for (const o of overridesFor(node, status.effective.overrides)) out.push(`Gana la política (${o.corporate}); tu perfil pedía ${o.personal}.`);
  if (node.kind === "agent" && node.data.kind === "agent") {
    const own = node.data.agent.models ?? {};
    if (!own.claude && !own.codex && !Object.keys(node.data.agent.files ?? {}).length) out.push("Sin modelo propio: hereda el del agente principal en cada cliente.");
  }
  return out;
}

/** Ruta legible: `~` en lugar de la carpeta personal. */
export function tildePath(path: string): string {
  const home = path.match(/^\/Users\/[^/]+|^\/home\/[^/]+/)?.[0];
  return home ? `~${path.slice(home.length)}` : path;
}

/** Segundos transcurridos desde `start`, refrescados cada 250 ms mientras está montado. */
export function Elapsed({ start }: { start: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);
  return <>{Math.max(0, Math.floor((now - start) / 1000))}</>;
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
              Editar
            </button>
          ) : (
            <button type="button" className="lz-btn" onClick={() => env.setSheet(true)}>
              Ver en el lienzo
            </button>
          )
        ) : (
          <button type="button" className="lz-btn icon" aria-pressed={fullOn} aria-label={fullOn ? "Volver al lienzo" : "Pantalla completa"} onClick={() => env.setFull(!env.full)}>
            <Icon name={fullOn ? "collapse" : "expand"} size={14} />
          </button>
        )}
        {menu.length > 0 && (
          <button type="button" className="lz-btn icon" aria-label={menuLabel} aria-haspopup="menu" aria-expanded={!!anchor} onClick={(e) => setAnchor(anchor ? null : e.currentTarget)}>
            <Icon name="dots" size={16} />
          </button>
        )}
        <button type="button" className="lz-btn icon" aria-label="Cerrar" onClick={env.onClose}>
          <Icon name="x" />
        </button>
      </div>
      {anchor && <Menu anchor={anchor} items={menu} label={menuLabel} align="end" onClose={() => setAnchor(null)} />}
    </div>
  );
}

/** Notas de los marcadores del nodo, cada una con la acción que lo resuelve dentro (§2.3). */
export function MarkNotes({ node, env, onCompare, onBringDisk }: { node: GraphNode; env: PieceEnv; onCompare?: (op: Op) => void; onBringDisk?: (op: Op) => void }) {
  const { status, model, actions, plan } = env;
  const driftOps = (plan?.ops ?? []).filter((o) => o.op === "conflict" && nodeForOp(o) === node.id);
  return (
    <>
      {node.marks.map((m, i) => {
        let body: ReactNode = m.detail;
        let acts: ReactNode = null;
        if (m.kind === "drift" && driftOps.length) {
          const op = driftOps[0];
          body = (
            <>
              Alguien editó <span className="lz-mono">{tildePath(op.path)}</span>.
            </>
          );
          acts = (
            <>
              {onCompare && (
                <button type="button" className="lz-link" onClick={() => onCompare(op)}>
                  Comparar
                </button>
              )}
              <button type="button" className="lz-link" onClick={() => actions.takeOver(op)}>
                Sustituir por la versión de Reins
              </button>
              {onBringDisk && (
                <button type="button" className="lz-link" onClick={() => onBringDisk(op)}>
                  Traer lo del disco a la pieza
                </button>
              )}
            </>
          );
        } else if (m.kind === "conflict") {
          const own = status.conflicts.find((c) => c.subjects.includes(node.id) || node.children.some((ch) => c.subjects.includes(ch)));
          if (own) body = own.message;
          acts = (
            <>
              <button type="button" className="lz-link" onClick={() => actions.ask(node, own)}>
                Resolver con el asistente
              </button>
              {own?.subjects
                .filter((s) => s !== node.id && model.nodes[s])
                .map((s) => (
                  <button key={s} type="button" className="lz-link" onClick={() => actions.open(s)}>
                    Abrir {model.nodes[s].name}
                  </button>
                ))}
            </>
          );
        } else if (m.kind === "missing-env") {
          acts = (
            <button type="button" className="lz-link" onClick={() => actions.openSheet("variables", m.detail.split(" ")[2])}>
              Definir variable
            </button>
          );
        } else if (m.kind === "not-loaded") {
          acts = (
            <button type="button" className="lz-link" onClick={() => actions.probe(node)}>
              Probar de nuevo
            </button>
          );
        } else if (m.kind === "error") {
          acts = (
            <button type="button" className="lz-link" onClick={() => actions.openSheet("health")}>
              Ver el error
            </button>
          );
        }
        return (
          <div key={i} className={m.kind === "error" ? "lz-note err" : m.kind === "quarantine" ? "lz-note plain" : "lz-note warn"}>
            <Icon name={MARK_ICON[m.kind]} />
            <div className="grow">
              {body}
              {acts && <div className="lz-actions">{acts}</div>}
            </div>
          </div>
        );
      })}
      {node.proposal && (
        <div className="lz-note plain">
          <Icon name="plus" />
          <div className="grow">
            La propuesta {node.proposal} cambia esta pieza. No se escribe nada hasta guardarla en el asistente.
            <div className="lz-actions">
              <button type="button" className="lz-link" onClick={() => actions.ask(null)}>
                Ver la propuesta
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
          Probando en los clientes · <Elapsed start={probe.startedAt} /> s
          <button type="button" className="lz-link muted" onClick={env.actions.cancelProbe}>
            Cancelar
          </button>
        </>
      ) : probe.phase === "error" ? (
        <span className="lz-muted">No se pudo probar: {probe.message}</span>
      ) : (
        <ProbeResult node={node} reports={probe.reports} />
      )}
    </div>
  );
}

function ProbeResult({ node, reports }: { node: GraphNode; reports: Partial<Record<Provider, VerifyReport>> }) {
  const kind = node.kind === "agent" ? "agent" : node.kind === "skill" ? "skill" : node.kind === "mcp" ? "mcp" : null;
  const lines = (Object.entries(reports) as [Provider, VerifyReport][]).map(([p, r]) => {
    if (!kind) return { ok: true, text: `${client[p]}: probado en ${Math.round(r.seconds)} s.` };
    const item = r.items.find((i) => i.kind === kind && i.name.replace(/_/g, "-") === node.name.replace(/_/g, "-"));
    if (!item) return { ok: true, text: `${client[p]}: no se instala aquí.` };
    const text = { verified: "Verificado: lo ve.", missing: "No cargado: no lo ve.", foreign: "Ajeno: lo ve, Reins no lo gestiona.", manual: "Sin comprobar: hay que mirarlo a mano." }[item.outcome];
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
    <div className="lz-ask1 lz-exit" role="group" aria-label="Cambios sin guardar">
      <Icon name="tri" />
      <span className="q">Tienes cambios sin guardar en {name}.</span>
      <button ref={keep} type="button" className="lz-btn line" onClick={onKeep}>
        Seguir editando
      </button>
      <button type="button" className="lz-btn" onClick={onDiscard}>
        Descartar
      </button>
      <button type="button" className="lz-btn primary" onClick={onSave}>
        Guardar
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
  return { name: next.name, incoming: { patches, body, note: "Cambios propuestos por el asistente, cargados sin guardar. Revísalos y guarda si te convencen." } };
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
