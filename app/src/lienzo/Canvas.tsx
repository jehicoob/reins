// Lienzo de la estructura (docs/spec/16-lienzo.md): vista desplazable y ampliable con los
// nodos del modelo, sus aristas y las etiquetas de conflicto.
//
// Interacción: arrastrar nodos (ratón o ⌥ + flechas, ajuste a 8 px), desplazar arrastrando el
// fondo, ampliar con ⌘ + rueda o el pellizco del trackpad, recorrer con las flechas e
// inspeccionar con Intro. La vista se controla desde fuera con `CanvasHandle` (encajar,
// asegurar que algo se ve, ampliar).

import { forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent, PointerEvent as ReactPointerEvent } from "react";
import type { Provider } from "../types";
import { Icon, MARK_ICON } from "./Icon";
import { ariaLabel, boundingBox, childrenAsNodes, edgeGeometry, labelSpot, nodeSize, snap, visibleFor } from "./graph";
import type { Box, GraphEdge, GraphModel, Positions } from "./graph";
import { tr } from "../i18n";

export interface CanvasHandle {
  /** Encaja los nodos visibles en la zona libre (escala máxima 100 %). */
  fit(duration?: number): void;
  /** Desplaza lo justo para que `ids` queden fuera de los paneles. */
  ensureVisible(ids: string[], duration?: number): void;
  /** Amplía o reduce alrededor del centro de la zona libre. */
  zoomBy(factor: number): void;
  /** Lleva el foco del teclado a un nodo. */
  focusNode(id: string): void;
}

interface Props {
  model: GraphModel;
  positions: Positions;
  expanded: Set<string>;
  selected: string | null;
  filter: Provider | "both";
  scope: "profile" | "policy";
  layers: boolean;
  /** Piezas que toca la propuesta abierta: lo demás baja al 30 %. */
  focusSet: Set<string> | null;
  /** Zona libre de paneles, en píxeles del lienzo. */
  region: () => Box;
  onSelect: (id: string) => void;
  onMove: (id: string, x: number, y: number) => void;
  onConflict: (edge: GraphEdge) => void;
  onScale: (scale: number) => void;
  onKey: (event: ReactKeyboardEvent) => void;
  /** La vista de pieza está a pantalla completa: el lienzo queda oculto e `inert`. */
  hidden?: boolean;
}

interface View {
  x: number;
  y: number;
  s: number;
}

const MIN = 0.5;
const MAX = 2;
const clampScale = (s: number) => Math.max(MIN, Math.min(MAX, s));
const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const easeIo = (t: number) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);

export const Canvas = forwardRef<CanvasHandle, Props>(function Canvas(props, ref) {
  const { model, positions, expanded, selected, filter, scope, layers, focusSet, region, onSelect, onMove, onConflict, onScale, onKey, hidden = false } = props;
  const host = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, s: 1 });
  const viewRef = useRef(view);
  viewRef.current = view;
  const anim = useRef<number | null>(null);
  const [hot, setHot] = useState<string | null>(null);
  const [hotEdge, setHotEdge] = useState<string | null>(null);
  const [drag, setDrag] = useState<{ id: string; x: number; y: number } | null>(null);
  const [focusId, setFocusId] = useState<string>("main");
  const nodeEls = useRef(new Map<string, HTMLButtonElement>());

  // Nodos que se dibujan: los de primer nivel y los hijos de grupos desplegados pequeños.
  const visible = useMemo(
    () =>
      model.order.filter((id) => {
        const n = model.nodes[id];
        if (!n.parent) return true;
        const g = model.nodes[n.parent];
        return expanded.has(g.id) && childrenAsNodes(g);
      }),
    [model, expanded],
  );

  const pos = useCallback(
    (id: string) => (drag && drag.id === id ? { x: drag.x, y: drag.y } : positions[id] ?? { x: 0, y: 0 }),
    [drag, positions],
  );

  const ghosted = useCallback(
    (id: string) => {
      if (scope !== "policy") return false;
      const n = model.nodes[id];
      return n.kind !== "main" && n.kind !== "group" && n.origin !== "corporate";
    },
    [model, scope],
  );
  const dimmed = useCallback(
    (id: string) => {
      const n = model.nodes[id];
      if (filter !== "both" && !n.clients.includes(filter)) return true;
      return !!focusSet && !focusSet.has(id);
    },
    [model, filter, focusSet],
  );

  // ---------- vista
  const animateTo = useCallback((target: View, duration = 0) => {
    if (anim.current) cancelAnimationFrame(anim.current);
    if (duration <= 0 || reducedMotion()) {
      setView(target);
      return;
    }
    const from = { ...viewRef.current };
    const start = performance.now();
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const k = easeIo(t);
      setView({ x: from.x + (target.x - from.x) * k, y: from.y + (target.y - from.y) * k, s: from.s + (target.s - from.s) * k });
      anim.current = t < 1 ? requestAnimationFrame(step) : null;
    };
    anim.current = requestAnimationFrame(step);
  }, []);

  useEffect(() => onScale(view.s), [view.s, onScale]);

  const fitIds = useCallback(
    (ids: string[], duration = 360) => {
      const R = region();
      const B = boundingBox(model, positions, ids);
      const pad = 36;
      const bw = B.r - B.l + pad * 2;
      const bh = B.b - B.t + pad * 2;
      const rw = R.r - R.l;
      const rh = R.b - R.t;
      const s = clampScale(Math.min(1, rw / bw, rh / bh));
      animateTo({ x: R.l + (rw - (B.r - B.l) * s) / 2 - B.l * s, y: R.t + (rh - (B.b - B.t) * s) / 2 - B.t * s, s }, duration);
    },
    [animateTo, model, positions, region],
  );

  const zoomAt = useCallback(
    (factor: number, cx?: number, cy?: number, duration = 0) => {
      const v = viewRef.current;
      const s2 = clampScale(v.s * factor);
      if (cx === undefined || cy === undefined) {
        const R = region();
        cx = (R.l + R.r) / 2;
        cy = (R.t + R.b) / 2;
      }
      animateTo({ x: cx - (cx - v.x) * (s2 / v.s), y: cy - (cy - v.y) * (s2 / v.s), s: s2 }, duration);
    },
    [animateTo, region],
  );

  useImperativeHandle(
    ref,
    () => ({
      fit: (duration = 360) => fitIds(visible.filter((id) => !ghosted(id)), duration),
      ensureVisible: (ids, duration = 320) => {
        const shown = ids.map((id) => visibleFor(model, id, expanded)).filter((id): id is string => !!id);
        if (shown.length === 0) return;
        const B = boundingBox(model, positions, shown);
        const v = viewRef.current;
        const R = region();
        const m = 28;
        // Si no cabe a la escala actual, se encuadra (alejando) en vez de desplazar.
        if ((B.r - B.l) * v.s > R.r - R.l - 2 * m || (B.b - B.t) * v.s > R.b - R.t - 2 * m) {
          fitIds(shown, duration);
          return;
        }
        const l = B.l * v.s + v.x;
        const r = B.r * v.s + v.x;
        const t = B.t * v.s + v.y;
        const b = B.b * v.s + v.y;
        let dx = 0;
        let dy = 0;
        if (r > R.r - m) dx = R.r - m - r;
        if (l + dx < R.l + m) dx = R.l + m - l;
        if (b > R.b - m) dy = R.b - m - b;
        if (t + dy < R.t + m) dy = R.t + m - t;
        if (dx || dy) animateTo({ x: v.x + dx, y: v.y + dy, s: v.s }, duration);
      },
      zoomBy: (factor) => zoomAt(factor, undefined, undefined, 160),
      focusNode: (id) => {
        setFocusId(id);
        nodeEls.current.get(id)?.focus({ preventScroll: true });
      },
    }),
    [animateTo, expanded, fitIds, ghosted, model, positions, region, visible, zoomAt],
  );

  // ---------- rueda, pellizco y desplazamiento
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      if (e.ctrlKey || e.metaKey) {
        zoomAt(Math.exp(-e.deltaY * 0.01), e.clientX - rect.left, e.clientY - rect.top);
      } else {
        const v = viewRef.current;
        setView({ ...v, x: v.x - e.deltaX, y: v.y - e.deltaY });
      }
    };
    // WebKit emite gestos propios para el pellizco del trackpad (no `wheel` con ctrlKey).
    let gestureBase = 1;
    const onGestureStart = (e: Event) => {
      e.preventDefault();
      gestureBase = viewRef.current.s;
    };
    const onGestureChange = (e: Event) => {
      e.preventDefault();
      const scale = (e as unknown as { scale: number }).scale ?? 1;
      const v = viewRef.current;
      zoomAt(clampScale(gestureBase * scale) / v.s);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("gesturestart", onGestureStart);
    el.addEventListener("gesturechange", onGestureChange);
    return () => {
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("gesturestart", onGestureStart);
      el.removeEventListener("gesturechange", onGestureChange);
    };
  }, [zoomAt]);

  const pan = useRef<{ x: number; y: number; vx: number; vy: number } | null>(null);
  const [panning, setPanning] = useState(false);
  const onBackgroundDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || e.target !== e.currentTarget) return;
    pan.current = { x: e.clientX, y: e.clientY, vx: viewRef.current.x, vy: viewRef.current.y };
    e.currentTarget.setPointerCapture(e.pointerId);
    setPanning(true);
  };
  const onBackgroundMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const p = pan.current;
    if (!p) return;
    setView({ ...viewRef.current, x: p.vx + e.clientX - p.x, y: p.vy + e.clientY - p.y });
  };
  const onBackgroundUp = () => {
    pan.current = null;
    setPanning(false);
  };

  // ---------- arrastre de nodos
  const press = useRef<{ id: string; sx: number; sy: number; ox: number; oy: number; moved: boolean } | null>(null);
  const frame = useRef<number | null>(null);
  // Última posición del arrastre: el estado de React puede ir un fotograma por detrás.
  const lastDrag = useRef<{ id: string; x: number; y: number } | null>(null);
  const onNodeDown = (id: string, e: ReactPointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    const p = positions[id] ?? { x: 0, y: 0 };
    press.current = { id, sx: e.clientX, sy: e.clientY, ox: p.x, oy: p.y, moved: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onNodeMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    const p = press.current;
    if (!p) return;
    const dx = (e.clientX - p.sx) / viewRef.current.s;
    const dy = (e.clientY - p.sy) / viewRef.current.s;
    if (!p.moved && Math.hypot(dx, dy) < 4) return;
    p.moved = true;
    const next = { id: p.id, x: p.ox + dx, y: p.oy + dy };
    lastDrag.current = next;
    if (frame.current) cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => setDrag(next));
  };
  const onNodeUp = (id: string) => {
    const p = press.current;
    press.current = null;
    if (frame.current) cancelAnimationFrame(frame.current);
    const last = lastDrag.current;
    lastDrag.current = null;
    if (p?.moved && last) {
      onMove(id, snap(last.x), snap(last.y));
      setDrag(null);
      return;
    }
    setDrag(null);
    if (p && !p.moved) {
      setFocusId(id);
      onSelect(id);
    }
  };

  // ---------- teclado: vecinos por posición y ⌥ + flechas para mover
  const neighbor = (id: string, dx: number, dy: number) => {
    const from = pos(id);
    let best: string | null = null;
    let bestScore = Infinity;
    for (const other of visible) {
      if (other === id || ghosted(other)) continue;
      const p = pos(other);
      const vx = p.x - from.x;
      const vy = p.y - from.y;
      const along = vx * dx + vy * dy;
      if (along <= 0) continue;
      const across = Math.abs(vx * dy - vy * dx);
      const score = along + across * 2;
      if (score < bestScore) {
        bestScore = score;
        best = other;
      }
    }
    return best;
  };
  const onNodeKey = (id: string, e: ReactKeyboardEvent<HTMLButtonElement>) => {
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = arrows[e.key];
    if (dir) {
      e.preventDefault();
      if (e.altKey) {
        const p = positions[id] ?? { x: 0, y: 0 };
        onMove(id, snap(p.x + dir[0] * 8), snap(p.y + dir[1] * 8));
        return;
      }
      const next = neighbor(id, dir[0], dir[1]);
      if (next) {
        setFocusId(next);
        nodeEls.current.get(next)?.focus({ preventScroll: false });
      }
      return;
    }
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelect(id);
      return;
    }
    onKey(e);
  };

  // ---------- aristas
  const shownEdges = useMemo(() => {
    const out: { edge: GraphEdge; from: string; to: string }[] = [];
    const seen = new Set<string>();
    for (const edge of model.edges) {
      const from = visibleFor(model, edge.from, expanded);
      const to = visibleFor(model, edge.to, expanded);
      if (!from || !to || from === to) continue;
      if (edge.kind === "child" && (!visible.includes(edge.to) || !visible.includes(edge.from))) continue;
      if (ghosted(from) || ghosted(to)) continue;
      const key = `${edge.kind}:${from}:${to}`;
      if (edge.kind === "conflict" ? seen.has(`${key}:${edge.resolved}`) : seen.has(key)) continue;
      seen.add(edge.kind === "conflict" ? `${key}:${edge.resolved}` : key);
      out.push({ edge, from, to });
    }
    return out;
  }, [expanded, ghosted, model, visible]);

  // Cajas de los nodos visibles, para que las etiquetas no los tapen.
  const obstacles = visible.map((id) => {
    const { w, h } = nodeSize(model.nodes[id]);
    const p = pos(id);
    return { l: p.x - w / 2 - 6, t: p.y - h / 2 - 6, r: p.x + w / 2 + 6, b: p.y + h / 2 + 6 };
  });
  const focusing = !!(hot || selected || hotEdge);
  const transform = `translate(${view.x}px, ${view.y}px) scale(${view.s})`;
  const inv = Math.min(1.15, Math.max(1, 1 / view.s)).toFixed(3);

  return (
    <div
      ref={host}
      className={panning ? "lz-canvas panning" : "lz-canvas"}
      style={{ backgroundPosition: `${view.x}px ${view.y}px`, backgroundSize: `${24 * view.s}px ${24 * view.s}px`, visibility: hidden ? "hidden" : undefined }}
      onPointerDown={onBackgroundDown}
      onPointerMove={onBackgroundMove}
      onPointerUp={onBackgroundUp}
      role="main"
      aria-label={tr("Estructura del harness", "Harness structure")}
      inert={hidden}
      aria-hidden={hidden || undefined}
      aria-describedby="lz-canvas-help"
    >
      <p id="lz-canvas-help" className="lz-sr">
        {tr("Flechas para ir a la pieza vecina, Intro para inspeccionar, Opción y flechas para mover. C capas, L lista, O ordenar.", "Arrow keys to move to a neighboring piece, Return to inspect, Option and arrow keys to move it. C layers, L list, O arrange.")}
      </p>
      <div className="lz-world" style={{ transform, ["--inv" as string]: inv }}>
        <svg className={focusing ? "lz-edges focusing" : "lz-edges"} aria-hidden="true">
          <defs>
            {/* Punta de las aristas de delegación (spec 19). */}
            <marker id="lz-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M0,0 L8,4 L0,8 z" className="lz-arrowhead" />
            </marker>
          </defs>
          {shownEdges.map(({ edge, from, to }) => {
            const g = edgeGeometry(edge, model.nodes[from], model.nodes[to], pos(from), pos(to), obstacles);
            const isHot = edge.kind === "conflict" || hotEdge === edge.id || (!!(hot || selected) && [from, to].includes((hot ?? selected) as string));
            const dim = dimmed(from) || dimmed(to);
            const cls = ["e", edge.kind === "conflict" && !edge.resolved ? "conflict" : "", edge.kind === "delegate" || edge.kind === "use" ? edge.kind : "", isHot ? "hot" : "", dim ? "dim" : ""].filter(Boolean).join(" ");
            return (
              <g key={edge.id}>
                <path className={cls} d={g.d} markerEnd={edge.kind === "delegate" ? "url(#lz-arrow)" : undefined} />
                {edge.kind !== "conflict" && (
                  <path className="hit" d={g.d} onPointerEnter={() => setHotEdge(edge.id)} onPointerLeave={() => setHotEdge(null)} style={{ pointerEvents: "stroke" }} />
                )}
              </g>
            );
          })}
        </svg>
        {shownEdges.map(({ edge, from, to }) => {
          const g = edgeGeometry(edge, model.nodes[from], model.nodes[to], pos(from), pos(to), obstacles);
          // Las etiquetas de conflicto (siempre visibles) buscan un hueco que no tape nodos.
          const spot = edge.kind === "conflict" ? labelSpot(g, obstacles, 150, 46) : { x: g.lx, y: g.ly };
          const style = { left: spot.x, top: spot.y, transform: g.left ? "translate(0, -50%)" : undefined, transformOrigin: g.left ? "0 50%" : undefined };
          if (edge.kind === "conflict" && edge.conflict) {
            const title = edge.conflict.kind === "overlap" ? tr("Se solapan", "Overlap") : edge.conflict.kind === "hook-event" ? tr("Mismo comando", "Same command") : edge.conflict.kind === "mcp-duplicate" ? tr("Duplicados", "Duplicates") : tr("Mismo nombre", "Same name");
            return (
              <button
                key={`l:${edge.id}`}
                type="button"
                className="lz-clabel"
                style={style}
                onClick={() => onConflict(edge)}
                aria-label={tr(`Conflicto: ${edge.conflict.message}${edge.resolved ? " La propuesta lo resuelve." : ""}`, `Conflict: ${edge.conflict.message}${edge.resolved ? " The proposal resolves it." : ""}`)}
              >
                <Icon name={edge.resolved ? "check" : "tri"} />
                <span>
                  {title}
                  <span className="sub">{edge.resolved ? tr("La propuesta lo resuelve", "The proposal resolves it") : tr("Sin resolver", "Unresolved")}</span>
                </span>
              </button>
            );
          }
          if (!edge.label) return null;
          const isHot = hotEdge === edge.id || (!!(hot ?? selected) && (hot ?? selected) !== "main" && [from, to].includes((hot ?? selected) as string));
          const length = Math.hypot(pos(to).x - pos(from).x, pos(to).y - pos(from).y);
          // Con la vista de pieza abierta, las etiquetas de sus aristas siguen visibles (DESIGN.md,
          // «Nodo · Seleccionado»); al pasar por otras aristas solo se ven si hay sitio.
          // Una etiqueta solo se ve si no tapa ningún nodo (caja aproximada por su texto). Con la
          // vista de pieza abierta, las de sus aristas siguen visibles (DESIGN.md, «Seleccionado»).
          const w = Math.min(250, 7 * (edge.label[0].length + (edge.label[1]?.length ?? 0))) / 2 + 10;
          const h = edge.label[1] ? 26 : 14;
          const cx = g.left ? spot.x + w : spot.x;
          const clear = !obstacles.some((o) => cx + w > o.l && cx - w < o.r && spot.y + h > o.t && spot.y - h < o.b);
          const show = !drag && isHot && clear && (length > 150 || (!!selected && (hot ?? selected) === selected));
          return (
            <div key={`l:${edge.id}`} className={`lz-elabel${edge.label[1] ? " long" : ""}${show ? " show" : ""}`} style={style} aria-hidden="true">
              {edge.label[1] ? (
                <>
                  <span className="lead">{edge.label[0]}</span>
                  {edge.label[1]}
                </>
              ) : (
                edge.label[0]
              )}
            </div>
          );
        })}
        {visible.map((id) => {
          const n = model.nodes[id];
          const { w, h } = nodeSize(n);
          const p = pos(id);
          const ghost = ghosted(id);
          const dim = dimmed(id);
          const mark = n.marks[0];
          const isGroupOpen = n.kind === "group" && expanded.has(id) && childrenAsNodes(n);
          const classes = [
            "lz-node",
            n.parent ? "child" : "",
            selected === id ? "sel" : "",
            n.proposal ? "prop" : "",
            n.foreign ? "foreign" : "",
            dim ? "dim" : "",
            ghost ? "ghost" : "",
            layers && n.origin === "corporate" ? "policy-fill" : "",
            drag?.id === id ? "dragging" : "",
          ]
            .filter(Boolean)
            .join(" ");
          const layerName = n.origin === "corporate" ? tr("Política", "Policy") : n.origin === "personal" ? tr("Perfil", "Profile") : n.foreign ? tr("Ajeno", "External") : tr("Varias capas", "Several layers");
          return (
            <button
              key={id}
              ref={(el) => {
                if (el) nodeEls.current.set(id, el);
                else nodeEls.current.delete(id);
              }}
              type="button"
              data-id={id}
              className={classes}
              style={{ width: w, height: h, translate: `${p.x - w / 2}px ${p.y - h / 2}px` }}
              tabIndex={focusId === id ? 0 : -1}
              aria-label={ariaLabel(n, dim)}
              aria-expanded={n.kind === "group" && childrenAsNodes(n) ? isGroupOpen : undefined}
              onPointerDown={(e) => onNodeDown(id, e)}
              onPointerMove={onNodeMove}
              onPointerUp={() => onNodeUp(id)}
              onPointerEnter={() => setHot(id)}
              onPointerLeave={() => setHot((h) => (h === id ? null : h))}
              onFocus={() => {
                setFocusId(id);
                setHot(id);
              }}
              onBlur={() => setHot((h) => (h === id ? null : h))}
              onKeyDown={(e) => onNodeKey(id, e)}
            >
              <span className={n.name.length > 18 ? "nm narrow" : "nm"}>
                <b>{n.name}</b>
              </span>
              {layers ? (
                <span className="sb">{layerName}</span>
              ) : mark ? (
                <span className={mark.kind === "error" ? "sb err" : mark.kind === "quarantine" ? "sb" : "sb warn"}>
                  <Icon name={MARK_ICON[mark.kind]} />
                  {mark.label}
                </span>
              ) : n.proposal ? (
                <span className="sb prop">{tr("Propuesta · ", "Proposal · ")}{n.proposal}</span>
              ) : n.overridden ? (
                <span className="sb">{tr("Gana la política", "The policy wins")}</span>
              ) : n.subline ? (
                <span className="sb">{n.subline}</span>
              ) : null}
              <span className="ring" />
            </button>
          );
        })}
      </div>
    </div>
  );
});
