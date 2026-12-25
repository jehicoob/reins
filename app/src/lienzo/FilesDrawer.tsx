// Cajón de archivos (shape §2.1, «Explorador de archivos»): lo que Reins escribe en cada
// cliente, la vista previa de una propuesta sobre esos archivos, la comparación con el disco
// cuando algo cambió fuera de Reins y el contenido de una skill.

import { useEffect, useMemo, useRef, useState } from "react";
import type { RefObject } from "react";
import { api, providerName } from "../api";
import { tildePath } from "../components";
import { FileBrowser } from "../views/LazyFileBrowser";
import type { FileImpact, Op, Plan, Provider } from "../types";
import { Code, compact, lineDiff } from "./Code";
import { Icon } from "./Icon";
import { TAG, entryView, usePieceFiles } from "./usePieceFiles";
import type { FileEntry } from "./usePieceFiles";

export type DrawerMode =
  | { kind: "generated"; node: string | null }
  | { kind: "proposal"; files: FileImpact[] }
  | { kind: "compare"; op: Op }
  | { kind: "folder"; root: string; title: string };

interface Props {
  mode: DrawerMode;
  plan: Plan | null;
  onClose: () => void;
  /** Deriva: tomar lo del disco como base para que el plan lo sustituya (spec 04). */
  onTakeOver?: (op: Op) => void;
}

type Entry = FileEntry;

export function FilesDrawer({ mode, plan, onClose, onTakeOver }: Props) {
  const title = useRef<HTMLElement>(null);
  // Lo que Reins escribe (de todo o de una pieza): la lógica la comparte con la vista de pieza.
  const generated = usePieceFiles(mode.kind === "generated" ? mode.node : null, plan, mode.kind === "generated");
  const other: Entry[] = useMemo(() => {
    if (mode.kind === "proposal") {
      return mode.files.map((f) => ({ id: f.id, label: f.label, path: f.path, provider: f.provider, op: f.op, tag: TAG[f.op] ?? null, before: f.before, after: f.preview, wholeFile: true, source: null }));
    }
    if (mode.kind === "compare") {
      return [{ id: mode.op.id, label: mode.op.label, path: mode.op.path, provider: mode.op.provider, op: mode.op.op, tag: "Cambió fuera", before: null, after: mode.op.preview, wholeFile: true, source: mode.op }];
    }
    return [];
  }, [mode]);
  const entries = mode.kind === "generated" ? generated.entries : other;
  const [picked, setPicked] = useState<string | null>(other[0]?.id ?? null);
  const [compareDisk, setCompareDisk] = useState<Record<string, string | null>>({});
  const current = mode.kind === "generated" ? generated.current : picked;
  const setCurrent = mode.kind === "generated" ? generated.setCurrent : setPicked;

  useEffect(() => {
    setPicked(other[0]?.id ?? null);
    title.current?.focus({ preventScroll: true });
  }, [other]);

  const entry = entries.find((e) => e.id === current) ?? null;

  // Comparación con el disco de una deriva abierta desde Aplicar.
  useEffect(() => {
    if (mode.kind !== "compare" || !entry || entry.id in compareDisk) return;
    api
      .browsePreview(entry.path, "")
      .then((p) => setCompareDisk((d) => ({ ...d, [entry.id]: p.text })))
      .catch(() => setCompareDisk((d) => ({ ...d, [entry.id]: null })));
  }, [entry, compareDisk, mode.kind]);

  if (mode.kind === "folder") {
    return (
      <section className="lz-panel lz-drawer" aria-label={`Archivos de ${mode.title}`} onKeyDown={(e) => e.key === "Escape" && onClose()}>
        <div className="lz-d-head">
          <div className="t">
            <b ref={title as RefObject<HTMLElement>} tabIndex={-1}>
              {mode.title}
            </b>
            <span className="lz-mono">{tildePath(mode.root)}</span>
          </div>
          <button type="button" className="lz-btn icon" aria-label="Cerrar archivos" onClick={onClose}>
            <Icon name="x" />
          </button>
        </div>
        <div style={{ flex: 1, minHeight: 0, overflow: "auto", padding: 12 }}>
          <FileBrowser root={mode.root} onClose={onClose} />
        </div>
      </section>
    );
  }

  const groups = (["claude", "codex"] as Provider[]).map((p) => ({ provider: p, items: entries.filter((e) => e.provider === p) })).filter((g) => g.items.length);
  let caption = "";
  let lines = null as ReturnType<typeof lineDiff> | null;
  if (entry) {
    if (mode.kind === "proposal") {
      caption = `Vista previa de la propuesta · ${entry.tag ?? ""}`;
      lines = lineDiff(entry.tag === "Crear" ? null : entry.before ?? "", entry.after);
    } else if (mode.kind === "compare") {
      const current = compareDisk[entry.id];
      caption =
        current === undefined
          ? "Leyendo el archivo…"
          : "− lo que hay ahora en el disco · + lo que escribe Reins. «Sustituir» no escribe nada todavía: al aplicar, lo del disco queda en el respaldo.";
      lines = current === undefined ? null : lineDiff(current ?? "", entry.after);
    } else {
      ({ caption, lines } = entryView(entry, generated.disk));
    }
  }

  return (
    <section className="lz-panel lz-drawer" aria-label="Archivos" onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <div className="lz-d-head">
        <div className="t">
          <b ref={title as RefObject<HTMLElement>} tabIndex={-1}>
            {mode.kind === "proposal" ? "Archivos que cambiarían" : mode.kind === "compare" ? "Comparar con el disco" : entry ? entry.label : "Archivos que escribe Reins"}
          </b>
          {entry && <span className="lz-mono" title={entry.path}>{tildePath(entry.path)}</span>}
        </div>
        {entry && (
          <button type="button" className="lz-btn" onClick={() => api.revealPath(entry.path).catch(() => undefined)}>
            Mostrar en Finder
          </button>
        )}
        {mode.kind === "compare" && onTakeOver && (
          <button
            type="button"
            className="lz-btn primary"
            title="No escribe nada todavía: al aplicar, lo que hay en el disco se guarda en el respaldo."
            onClick={() => onTakeOver(mode.op)}
          >
            Sustituir por la versión de Reins
          </button>
        )}
        <button type="button" className="lz-btn icon" aria-label="Cerrar archivos" onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-d-body">
        <nav className="lz-d-list" aria-label="Archivos">
          {entries.length === 0 && <p className="lz-hint" style={{ padding: 10 }}>No hay archivos para esta pieza.</p>}
          {groups.map((g) => (
            <div key={g.provider}>
              <div className="grp">{providerName[g.provider]}</div>
              {g.items.map((e) => (
                <button key={e.id} type="button" aria-current={e.id === current} onClick={() => setCurrent(e.id)} title={e.path}>
                  <span className="nm">
                    {e.path.split("/").pop()?.replace(/#.*/, "") || e.label}
                    {/* Varias entradas pueden compartir archivo (.claude.json): la pieza las distingue. */}
                    <small>{e.label}</small>
                  </span>
                  {e.tag && <span className="op">{e.tag}</span>}
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="lz-d-view">
          {entry ? (
            <>
              <div className="lz-d-cap">
                <span>{entry.label}</span>
                <span>{caption}</span>
              </div>
              {lines ? <Code lines={mode.kind === "generated" && !entry.tag ? lines : compact(lines, 6)} /> : <p className="lz-hint">Sin vista previa: es un enlace simbólico, una carpeta o una entrada sin contenido propio.</p>}

            </>
          ) : (
            <p className="lz-hint">Elige un archivo.</p>
          )}
        </div>
      </div>
    </section>
  );
}
