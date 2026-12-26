// Panel Aplicar: archivos que cambian, su diferencia y aplicación con respaldo (shape §3.4).
//
// El núcleo devuelve solo el resultado final de aplicar: mientras escribe, el panel enseña el
// tiempo transcurrido, sin pasos por archivo inventados. La deriva (un archivo que cambió fuera
// de Reins) bloquea la aplicación: el núcleo no sobrescribe a ciegas.

import { useEffect, useRef, useState } from "react";
import { api, errorText, providerName } from "../api";
import { count, tildePath } from "../components";
import type { Op, OpKind, Plan, Problem } from "../types";
import { Code, compact, lineDiff } from "./Code";
import { Icon } from "./Icon";
import { nodeForOp } from "./graph";
import { ProblemNote } from "./Problems";
import type { RunAction } from "./Problems";
import { tr } from "../i18n";

const VERB: Record<OpKind, string> = { create: tr("Crear", "Create"), update: tr("Actualizar", "Update"), remove: tr("Quitar", "Remove"), conflict: tr("Cambió fuera", "Changed outside"), unchanged: tr("Sin cambios", "No changes") };

type Phase = { kind: "idle" } | { kind: "running"; startedAt: number } | { kind: "done"; applied: number; backup: string | null } | { kind: "error"; message: string };

interface Props {
  plan: Plan | null;
  /** Problemas detectados; los que impiden aplicar se resuelven aquí mismo (spec 24). */
  problems: Problem[] | null;
  /** Por qué no se pudo calcular el plan: nunca se presenta como «sin cambios». */
  planError: string | null;
  onResolve: RunAction;
  askBlocked: string | null;
  scopeLabel: string;
  onApplied: (ids: string[]) => void;
  onHistory: () => void;
  /** Abre la vista de la pieza de una fila del plan (pestaña «Lo que se escribe»). */
  onOpenPiece?: (node: string) => void;
  /** Avisa de que empieza o termina una aplicación (por ejemplo, para no actualizar la app). */
  onRunningChange?: (running: boolean) => void;
  onClose: () => void;
}

export function ApplyPanel({ plan, problems, planError, onResolve, askBlocked, scopeLabel, onApplied, onHistory, onOpenPiece, onRunningChange, onClose }: Props) {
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
  const blockers = (problems ?? []).filter((p) => p.level === "error");
  const blocked = drift.length > 0 || errors.length > 0 || planError !== null;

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

  // Un destino que Reins no puede tocar ya sale arriba con sus acciones.
  const shown = ops.filter((o) => o.op !== "conflict" || !blockers.some((p) => p.id.endsWith(`:${o.id}`)));
  const done = phase.kind === "done";
  const reasonId = "lz-apply-blocked";

  return (
    <aside className="lz-panel lz-side" aria-labelledby="lz-apply-title">
      <div className="lz-ph">
        <div className="t">
          <h2 id="lz-apply-title" ref={title} tabIndex={-1}>
            {done ? tr("Cambios aplicados", "Changes applied") : planError ? tr("No se pudieron calcular los cambios", "Could not work out the changes") : ops.length === 0 ? tr("Nada que aplicar", "Nothing to apply") : tr(`Aplicar ${count(writable.length, "archivo", "archivos")}`, `Apply ${count(writable.length, "file", "files")}`)}
          </h2>
          <div className="meta">
            {scopeLabel} · {[...new Set(ops.map((o) => providerName[o.provider]))].join(tr(" y ", " and ")) || tr("sin clientes", "no clients")}
          </div>
        </div>
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar", "Close")} onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-pb">
        {done && (
          <div className="lz-note ok plain" role="status">
            <Icon name="check" />
            <div className="grow">
              {tr("Aplicado: ", "Applied: ")}{count(phase.applied, tr("cambio", "change"), tr("cambios", "changes"))}{tr(". Respaldo guardado; puedes revertirlo en", ". Backup saved; you can revert it in")}{" "}
              <button type="button" className="lz-link" onClick={onHistory}>
                {tr("Historial", "History")}
              </button>
              .
            </div>
          </div>
        )}
        {phase.kind === "error" && (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">{tr("No se aplicó: ", "Not applied: ")}{phase.message}</div>
          </div>
        )}
        {!done && planError && !blockers.some((p) => p.id === "operation:plan") && (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">{planError}</div>
          </div>
        )}
        {!done && blocked && (
          <div id={reasonId}>
            <p className="lz-lead">
              {blockers.length > 0
                ? tr(`${count(blockers.length, "problema impide", "problemas impiden")} aplicar. Resuélvelos y vuelve a revisar.`, `${count(blockers.length, "problem prevents", "problems prevent")} applying. Resolve them and review again.`)
                : tr("Hay algo que impide aplicar.", "Something prevents applying.")}
            </p>
            {blockers.map((p) => (
              <ProblemNote key={p.id} problem={p} run={onResolve} askBlocked={askBlocked} />
            ))}
          </div>
        )}
        {ops.length === 0 && !done && !planError && <p className="lz-lead lz-muted">{tr("Tu configuración ya coincide con lo que escribe Reins.", "Your configuration already matches what Reins writes.")}</p>}
        {shown.length > 0 && (
          <ul className="lz-rows">
            {shown.map((op) => {
              const isOpen = open === op.id;
              const lines = op.op === "update" && op.id in disk ? lineDiff(disk[op.id], op.preview) : op.preview ? lineDiff(op.op === "create" ? null : "", op.preview).map((l) => ({ ...l, op: op.op === "create" ? ("+" as const) : (" " as const) })) : [];
              return (
                <li key={op.id}>
                  <button type="button" className="rbtn" aria-expanded={isOpen} onClick={() => toggle(op)}>
                    <span className={op.op === "conflict" ? "verb drift" : "verb"}>{VERB[op.op]}</span>
                    <span className="path">{tildePath(op.path)}</span>
                    <span className="st">
                      {op.label} · {providerName[op.provider]}
                    </span>
                  </button>
                  {isOpen && (
                    <div className="diffwrap">
                      {op.reason && <p className="lz-hint" style={{ marginTop: 0 }}>{op.reason}</p>}
                      {lines.length > 0 ? <Code lines={compact(lines, 4)} /> : <p className="lz-hint">{tr("Sin contenido que mostrar (enlace o eliminación).", "No content to show (link or removal).")}</p>}
                      {onOpenPiece && nodeForOp(op) && (
                        <button type="button" className="lz-link" style={{ marginTop: 8 }} onClick={() => onOpenPiece(nodeForOp(op)!)}>
                          {tr("Abrir ", "Open ")}{op.label.replace(/^(subagente|subagent|skill|MCP|hook) /, "").split(" (")[0]}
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
                {tr("Aplicando ", "Applying ")}{count(writable.length, tr("archivo", "file"), tr("archivos", "files"))}{tr("… no cierres Reins · ", "… don't close Reins · ")}{Math.max(0, Math.floor((now - phase.startedAt) / 1000))} s
              </span>
            ) : (
              tr("Se guarda un respaldo antes de escribir. Puedes revertirlo en Historial.", "A backup is saved before writing. You can revert it in History.")
            )}
          </p>
          <div className="lz-actions">
            <button type="button" className="lz-btn primary" disabled={blocked || phase.kind === "running" || writable.length === 0} aria-describedby={blocked ? reasonId : undefined} onClick={apply}>
              {tr("Aplicar con respaldo", "Apply with backup")}
            </button>
            <button type="button" className="lz-btn line" onClick={onClose}>
              {tr("Cancelar", "Cancel")}
            </button>
          </div>
        </div>
      )}
      {done && (
        <div className="lz-pf">
          <button type="button" className="lz-btn primary" onClick={onClose}>
            {tr("Cerrar", "Close")}
          </button>
        </div>
      )}
    </aside>
  );
}
