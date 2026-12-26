// Panel de catálogo del lienzo (docs/spec/19-perfiles-modulares.md, «Lienzo de composición»;
// propuesta docs/design/proposals/composicion-lienzo.md, C1-C4).
//
// Lista las piezas del catálogo personal y del corporativo activo por tipo. Una pieza se
// arrastra (eventos de puntero, no arrastre HTML5: Tauri reserva el de archivos) y se suelta
// sobre el agente principal o un subagente. Pulsar una fila sin arrastrar abre «Añadir a…»,
// que es también la alternativa por teclado. Las reglas de qué se conecta a qué viven en el
// núcleo: aquí solo se decide el destino.

import { useEffect, useMemo, useRef, useState } from "react";
import type { CatalogListing, PieceKind, PieceSummary } from "../types";
import { Icon } from "./Icon";
import { tr } from "../i18n";

/** Pieza que se suelta. */
export interface DroppedPiece {
  kind: PieceKind;
  name: string;
  corporate: boolean;
}

const TABS: { kind: PieceKind; label: string; key: keyof CatalogListing["personal"] }[] = [
  { kind: "skill", label: "Skills", key: "skills" },
  { kind: "agent", label: tr("Subagentes", "Subagents"), key: "agents" },
  { kind: "mcp", label: "MCP", key: "mcp" },
  { kind: "hook", label: "Hooks", key: "hooks" },
  { kind: "instructions", label: tr("Instrucciones", "Instructions"), key: "instructions" },
];

interface Props {
  listing: CatalogListing | null;
  /** Subagentes del perfil, para «Añadir a…». */
  agents: string[];
  narrow: boolean;
  onDrop: (piece: DroppedPiece, nodeId: string | null) => void;
  onClose: () => void;
}

export function CatalogPanel({ listing, agents, narrow, onDrop, onClose }: Props) {
  const [tab, setTab] = useState<PieceKind>("skill");
  const [query, setQuery] = useState("");
  const [menuFor, setMenuFor] = useState<{ piece: DroppedPiece; x: number; y: number } | null>(null);
  const [drag, setDrag] = useState<{ piece: DroppedPiece; x: number; y: number; started: boolean } | null>(null);
  const start = useRef<{ x: number; y: number } | null>(null);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    search.current?.focus();
  }, []);

  const rows = useMemo(() => {
    const t = TABS.find((x) => x.kind === tab);
    if (!listing || !t) return [] as (PieceSummary & { corporate: boolean })[];
    const q = query.trim().toLowerCase();
    const match = (p: PieceSummary) => !q || p.name.toLowerCase().includes(q) || p.description.toLowerCase().includes(q);
    return [
      ...listing.personal[t.key].filter(match).map((p) => ({ ...p, corporate: false })),
      ...(listing.corporate?.[t.key] ?? []).filter(match).map((p) => ({ ...p, corporate: true })),
    ];
  }, [listing, tab, query]);

  // Arrastre: umbral de 4 px; al soltar se busca el nodo bajo el puntero.
  useEffect(() => {
    if (!drag) return;
    const move = (e: PointerEvent) => {
      const s = start.current;
      const started = drag.started || (!!s && Math.hypot(e.clientX - s.x, e.clientY - s.y) > 4);
      setDrag((d) => (d ? { ...d, x: e.clientX, y: e.clientY, started } : d));
      document.querySelectorAll(".lz-node.drop-hot").forEach((n) => n.classList.remove("drop-hot"));
      if (started) {
        const node = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest(".lz-node");
        node?.classList.add("drop-hot");
      }
    };
    const up = (e: PointerEvent) => {
      document.querySelectorAll(".lz-node.drop-hot").forEach((n) => n.classList.remove("drop-hot"));
      const d = drag;
      setDrag(null);
      if (!d.started) {
        setMenuFor({ piece: d.piece, x: e.clientX, y: e.clientY });
        return;
      }
      const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
      const node = el?.closest(".lz-node") as HTMLElement | null;
      if (node?.dataset.id) onDrop(d.piece, node.dataset.id);
      else if (el?.closest(".lz-canvas")) onDrop(d.piece, null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
  }, [drag, onDrop]);

  const current = TABS.find((t) => t.kind === tab);

  return (
    <aside className={narrow ? "lz-panel lz-cat narrow" : "lz-panel lz-cat"} aria-labelledby="lz-cat-title">
      <div className="lz-cat-head">
        <h2 id="lz-cat-title">{tr("Añadir piezas", "Add pieces")}</h2>
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar el catálogo", "Close the catalog")} onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-seg lz-cat-tabs" role="tablist" aria-label={tr("Tipo de pieza", "Piece type")}>
        {TABS.map((t) => (
          <button key={t.kind} type="button" role="tab" aria-selected={tab === t.kind} aria-pressed={tab === t.kind} onClick={() => setTab(t.kind)}>
            {t.label}
          </button>
        ))}
      </div>
      <label className="lz-sr" htmlFor="lz-cat-search">
        {tr("Buscar en ", "Search in ")}{current?.label}
      </label>
      <input id="lz-cat-search" ref={search} className="lz-cat-search" placeholder={tr(`Buscar en ${current?.label.toLowerCase()}`, `Search ${current?.label.toLowerCase()}`)} value={query} onChange={(e) => setQuery(e.target.value)} />
      <p className="lz-hint lz-cat-help">{tr("Arrastra una pieza al agente principal o a un subagente, o pulsa para elegir dónde añadirla.", "Drag a piece onto the main agent or a subagent, or click it to choose where to add it.")}</p>
      <ul className="lz-cat-list" role="list">
        {rows.length === 0 && <li className="lz-hint">{listing ? tr("Nada que coincida.", "No matches.") : tr("Leyendo el catálogo…", "Reading the catalog…")}</li>}
        {rows.map((p) => (
          <li key={`${p.corporate ? "c" : "p"}:${p.name}`}>
            <button
              type="button"
              className="lz-cat-row"
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                start.current = { x: e.clientX, y: e.clientY };
                setDrag({ piece: { kind: tab, name: p.name, corporate: p.corporate }, x: e.clientX, y: e.clientY, started: false });
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  const r = e.currentTarget.getBoundingClientRect();
                  setMenuFor({ piece: { kind: tab, name: p.name, corporate: p.corporate }, x: r.right, y: r.top });
                }
              }}
            >
              <span className="nm">
                {p.name}
                {p.corporate && <span className="lz-muted">{tr(" · corporativo", " · corporate")}</span>}
              </span>
              {p.description && <span className="ds">{p.description}</span>}
            </button>
          </li>
        ))}
      </ul>
      {drag?.started && (
        <div className="lz-drag-ghost" style={{ left: drag.x + 12, top: drag.y + 8 }} aria-hidden="true">
          {drag.piece.name}
        </div>
      )}
      {menuFor && (
        <div className="lz-pop lz-cat-menu" role="menu" aria-label={tr(`Añadir ${menuFor.piece.name} a…`, `Add ${menuFor.piece.name} to…`)} style={{ left: Math.min(menuFor.x, window.innerWidth - 260), top: Math.min(menuFor.y, window.innerHeight - 240) }}>
          <p className="lz-hint" style={{ margin: "0 0 6px" }}>
            {tr("Añadir «", "Add “")}{menuFor.piece.name}{tr("» a…", "” to…")}
          </p>
          <button type="button" role="menuitem" className="lz-link" autoFocus onClick={() => (onDrop(menuFor.piece, "main"), setMenuFor(null))}>
            {tr("Agente principal", "Main agent")}
          </button>
          {menuFor.piece.kind !== "instructions" &&
            agents
              .filter((a) => !(menuFor.piece.kind === "agent" && a === menuFor.piece.name))
              .map((a) => (
                <button key={a} type="button" role="menuitem" className="lz-link" onClick={() => (onDrop(menuFor.piece, `agent:${a}`), setMenuFor(null))}>
                  {a}
                </button>
              ))}
          <button type="button" role="menuitem" className="lz-link muted" onClick={() => setMenuFor(null)}>
            {tr("Cancelar", "Cancel")}
          </button>
        </div>
      )}
    </aside>
  );
}
