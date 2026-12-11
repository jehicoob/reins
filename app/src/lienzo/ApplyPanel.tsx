// Panel Aplicar: archivos que cambian, su diferencia y aplicación con respaldo (shape §3.4).
//
// El núcleo devuelve solo el resultado final de aplicar: mientras escribe, el panel enseña el
// tiempo transcurrido, sin pasos por archivo inventados. La deriva (un archivo que cambió fuera
// de Reins) bloquea la aplicación: el núcleo no sobrescribe a ciegas.

import { useEffect, useRef, useState } from "react";
import { api, errorText, providerName } from "../api";
import { count } from "../components";
import type { Op, OpKind, Plan } from "../types";
import { Code, compact, lineDiff } from "./Code";
import { Icon } from "./Icon";
import { nodeForOp } from "./graph";

const VERB: Record<OpKind, string> = { create: "Crear", update: "Actualizar", remove: "Quitar", conflict: "Cambió fuera", unchanged: "Sin cambios" };

type Phase = { kind: "idle" } | { kind: "running"; startedAt: number } | { kind: "done"; applied: number; backup: string | null } | { kind: "error"; message: string };

interface Props {
  plan: Plan | null;
  scopeLabel: string;
  onApplied: (ids: string[]) => void;
  onCompare: (op: Op) => void;
  onHistory: () => void;
  /** Abre la vista de la pieza de una fila del plan (pestaña «Lo que se escribe»). */
  onOpenPiece?: (node: string) => void;
  /** Avisa de que empieza o termina una aplicación (por ejemplo, para no actualizar la app). */
  onRunningChange?: (running: boolean) => void;
  onClose: () => void;
}

/** Ruta legible: `~` en lugar de la carpeta personal. */
export function tilde(path: string): string {
  const home = path.match(/^\/Users\/[^/]+|^\/home\/[^/]+/)?.[0];
  return home ? `~${path.slice(home.length)}` : path;
}

export function ApplyPanel({ plan, scopeLabel, onApplied, onCompare, onHistory, onOpenPiece, onRunningChange, onClose }: Props) {
  const title = useRef<HTMLHeadingElement>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [disk, setDisk] = useState<Record<string, string | null>>({});
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const [now, setNow] = useState(Date.now());

  useEffect(() => title.current?.focus({ preventScroll: true }), []);
  useEffect(() => {
    if (phase.kind !== "running") return;
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, [phase.kind]);

  const ops = (plan?.ops ?? []).filter((o) => o.op !== "unchanged");
  const drift = ops.filter((o) => o.op === "conflict");
  const errors = (plan?.findings ?? []).filter((f) => f.level === "error");
  const writable = ops.filter((o) => o.op !== "conflict");
  const blocked = drift.length > 0 || errors.length > 0;

  // Para un archivo completo (subagentes, instrucciones), la diferencia es contra el disco.
  async function toggle(op: Op) {
    const next = open === op.id ? null : op.id;
    setOpen(next);
    if (next && op.op === "update" && op.id.endsWith("#file") && !(op.id in disk)) {
      try {
        const current = await api.browsePreview(op.path, "");
        setDisk((d) => ({ ...d, [op.id]: current.text }));
      } catch {
        setDisk((d) => ({ ...d, [op.id]: null }));
      }
    }
  }

  async function apply() {
    setPhase({ kind: "running", startedAt: Date.now() });
    // Se avisa alrededor de la propia llamada: aunque se cierre el panel, el aviso dura lo que
    // dura la escritura en el núcleo.
    onRunningChange?.(true);
    try {
      const report = await api.apply();
      setPhase({ kind: "done", applied: report.applied, backup: report.backup });
      onApplied(writable.map((o) => o.id));
    } catch (err) {
      setPhase({ kind: "error", message: errorText(err) });
    } finally {
      onRunningChange?.(false);
    }
  }

  const done = phase.kind === "done";
  const reasonId = "lz-apply-blocked";

  return (
    <aside className="lz-panel lz-side" aria-labelledby="lz-apply-title">
      <div className="lz-ph">
        <div className="t">
          <h2 id="lz-apply-title" ref={title} tabIndex={-1}>
            {done ? "Cambios aplicados" : ops.length === 0 ? "Nada que aplicar" : `Aplicar ${count(writable.length, "archivo", "archivos")}`}
          </h2>
          <div className="meta">
            {scopeLabel} · {[...new Set(ops.map((o) => providerName[o.provider]))].join(" y ") || "sin clientes"}
          </div>
        </div>
        <button type="button" className="lz-btn icon" aria-label="Cerrar" onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-pb">
        {done && (
          <div className="lz-note ok plain" role="status">
            <Icon name="check" />
            <div className="grow">
              Aplicado: {count(phase.applied, "cambio", "cambios")}. Respaldo guardado; puedes revertirlo en{" "}
              <button type="button" className="lz-link" onClick={onHistory}>
                Historial
              </button>
              .
            </div>
          </div>
        )}
        {phase.kind === "error" && (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">No se aplicó: {phase.message}</div>
          </div>
        )}
        {!done && drift.length > 0 && (
          <div className="lz-note warn" id={reasonId} role="alert">
            <Icon name="rhomb" />
            <div className="grow">
              {count(drift.length, "archivo cambió", "archivos cambiaron")} fuera de Reins. Reins no los sobrescribe sin preguntar: pulsa cada uno para
              compararlo y elige «Sustituir por la versión de Reins» (lo del disco queda en el respaldo) o adopta el cambio.
            </div>
          </div>
        )}
        {!done && errors.length > 0 && (
          <div className="lz-note err" id={drift.length ? undefined : reasonId} role="alert">
            <Icon name="error" />
            <div className="grow">
              No se puede aplicar: {count(errors.length, "error de validación", "errores de validación")}.
              <ul className="lz-cl" style={{ marginLeft: 0, marginTop: 6 }}>
                {errors.map((f, i) => (
                  <li key={i}>
                    <span className="lz-mono">{f.subject}</span> · {f.message}
                  </li>
                ))}
              </ul>
            </div>
          </div>
        )}
        {ops.length === 0 && !done && <p className="lz-lead lz-muted">Tu configuración ya coincide con lo que escribe Reins.</p>}
        {ops.length > 0 && (
          <ul className="lz-rows">
            {ops.map((op) => {
              const isOpen = open === op.id;
              const lines = op.op === "update" && op.id in disk ? lineDiff(disk[op.id], op.preview) : op.preview ? lineDiff(op.op === "create" ? null : "", op.preview).map((l) => ({ ...l, op: op.op === "create" ? ("+" as const) : (" " as const) })) : [];
              return (
                <li key={op.id}>
                  <button type="button" className="rbtn" aria-expanded={isOpen} onClick={() => (op.op === "conflict" ? onCompare(op) : toggle(op))}>
                    <span className={op.op === "conflict" ? "verb drift" : "verb"}>{VERB[op.op]}</span>
                    <span className="path">{tilde(op.path)}</span>
                    <span className="st">
                      {op.label} · {providerName[op.provider]}
                    </span>
                  </button>
                  {isOpen && (
                    <div className="diffwrap">
                      {op.reason && <p className="lz-hint" style={{ marginTop: 0 }}>{op.reason}</p>}
                      {lines.length > 0 ? <Code lines={compact(lines, 4)} /> : <p className="lz-hint">Sin contenido que mostrar (enlace o eliminación).</p>}
                      {onOpenPiece && nodeForOp(op) && (
                        <button type="button" className="lz-link" style={{ marginTop: 8 }} onClick={() => onOpenPiece(nodeForOp(op)!)}>
                          Abrir {op.label.replace(/^(subagente|skill|MCP|hook) /, "").split(" (")[0]}
                        </button>
                      )}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
      {!done && ops.length > 0 && (
        <div className="lz-pf" style={{ display: "block" }}>
          <p className="lz-muted" style={{ fontSize: 13, marginBottom: 10 }}>
            {phase.kind === "running" ? (
              <span role="status">
                Aplicando {count(writable.length, "archivo", "archivos")}… no cierres Reins · {Math.max(0, Math.floor((now - phase.startedAt) / 1000))} s
              </span>
            ) : (
              "Se guarda un respaldo antes de escribir. Puedes revertirlo en Historial."
            )}
          </p>
          <div className="lz-actions">
            <button type="button" className="lz-btn primary" disabled={blocked || phase.kind === "running" || writable.length === 0} aria-describedby={blocked ? reasonId : undefined} onClick={apply}>
              Aplicar con respaldo
            </button>
            <button type="button" className="lz-btn line" onClick={onClose}>
              Cancelar
            </button>
          </div>
        </div>
      )}
      {done && (
        <div className="lz-pf">
          <button type="button" className="lz-btn primary" onClick={onClose}>
            Cerrar
          </button>
        </div>
      )}
    </aside>
  );
}
