// Cambios: plan por provider, aplicación con confirmación y reversión.

import { useCallback, useEffect, useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Badge, Busy, Empty, Findings, Section, count, type Tone } from "../components";
import type { OpKind, Plan } from "../types";
import { tr } from "../i18n";

const opLabel: Record<OpKind, string> = {
  create: tr("crear", "create"),
  update: tr("actualizar", "update"),
  unchanged: tr("sin cambios", "no changes"),
  remove: tr("quitar", "remove"),
  conflict: tr("conflicto", "conflict"),
};
const opTone: Record<OpKind, Tone> = {
  create: "success",
  update: "info",
  unchanged: "neutral",
  remove: "warning",
  conflict: "danger",
};

type Pending = "apply" | "rollback" | null;
type Result = { tone: "success" | "danger"; text: string } | null;

export function Changes({ onApplied }: { onApplied: () => void }) {
  const [plan, setPlan] = useState<Plan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<Pending>(null);
  const [running, setRunning] = useState<Pending>(null);
  const [result, setResult] = useState<Result>(null);
  const [showUnchanged, setShowUnchanged] = useState(false);

  const load = useCallback(() => {
    setError(null);
    api
      .plan()
      .then(setPlan)
      .catch((err) => setError(errorText(err)));
  }, []);

  useEffect(load, [load]);

  async function run(action: Exclude<Pending, null>) {
    setConfirming(null);
    setRunning(action);
    setResult(null);
    try {
      if (action === "apply") {
        const report = await api.apply();
        setResult({ tone: "success", text: tr(`Aplicado: ${count(report.applied, "cambio", "cambios")}. Respaldo ${report.backup ?? "—"}.`, `Applied: ${count(report.applied, "change", "changes")}. Backup ${report.backup ?? "—"}.`) });
      } else {
        const report = await api.rollback();
        setResult({ tone: "success", text: tr(`Revertido el respaldo ${report.backup} (${count(report.restored.length, "archivo", "archivos")}).`, `Backup ${report.backup} reverted (${count(report.restored.length, "file", "files")}).`) });
      }
      onApplied();
      load();
    } catch (err) {
      setResult({ tone: "danger", text: errorText(err) });
    } finally {
      setRunning(null);
    }
  }

  if (error) return <Alert tone="danger">{tr("No se pudo calcular el plan: ", "Could not work out the plan: ")}{error}</Alert>;
  if (!plan) return <Busy label={tr("Calculando cambios…", "Working out changes…")} />;

  const changes = plan.ops.filter((o) => o.op === "create" || o.op === "update" || o.op === "remove").length;
  const conflicts = plan.ops.filter((o) => o.op === "conflict").length;
  const errors = plan.findings.filter((f) => f.level === "error").length;
  const canApply = changes > 0 && conflicts === 0 && errors === 0;
  const visible = plan.ops.filter((o) => showUnchanged || o.op !== "unchanged");
  const hidden = plan.ops.length - visible.length;

  return (
    <>
      <Section
        title="Plan"
        actions={
          <>
            <button type="button" onClick={load} disabled={running !== null}>
              {tr("Recalcular", "Recalculate")}
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => setConfirming("rollback")}
              disabled={running !== null}
            >
              {tr("Revertir última aplicación", "Revert last apply")}
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => setConfirming("apply")}
              disabled={!canApply || running !== null}
            >
              {running === "apply" ? tr("Aplicando…", "Applying…") : tr(`Aplicar ${count(changes, "cambio", "cambios")}`, `Apply ${count(changes, "change", "changes")}`)}
            </button>
          </>
        }
      >
        {confirming && (
          <div className="confirm" role="group" aria-label={tr("Confirmación", "Confirmation")}>
            <p>
              {confirming === "apply"
                ? tr(`Se modificarán ${count(changes, "destino", "destinos")}. Antes se guarda un respaldo para poder revertir.`, `${count(changes, "target", "targets")} will be modified. A backup is saved first so you can revert.`)
                : tr("Se restaurarán los archivos del último respaldo. Si alguno cambió después, no se tocará nada.", "The files from the last backup will be restored. If any of them changed afterwards, nothing will be touched.")}
            </p>
            <div className="confirm-actions">
              <button type="button" onClick={() => setConfirming(null)}>
                {tr("Cancelar", "Cancel")}
              </button>
              <button type="button" className="primary" onClick={() => run(confirming)} autoFocus>
                {tr("Confirmar", "Confirm")}
              </button>
            </div>
          </div>
        )}
        {running === "rollback" && <Busy label={tr("Revirtiendo…", "Reverting…")} />}
        {result && <Alert tone={result.tone}>{result.text}</Alert>}
        {(conflicts > 0 || errors > 0) && (
          <Alert tone="warning">
            {tr("No se puede aplicar: ", "Cannot apply: ")}{count(conflicts, tr("conflicto", "conflict"), tr("conflictos", "conflicts"))} {tr("y", "and")} {count(errors, "error", tr("errores", "errors"))}{tr(". Resuélvelos o quita esos elementos de la capa.", ". Resolve them or remove those items from the layer.")}
          </Alert>
        )}

        {plan.ops.length === 0 ? (
          <Empty>{tr("Sin operaciones: no hay nada declarado ni gestionado por Reins.", "No operations: nothing is declared or managed by Reins.")}</Empty>
        ) : (
          <ul className="rows">
            {visible.map((op) => (
              <li key={op.id} className="row">
                <Badge tone={opTone[op.op]}>{opLabel[op.op]}</Badge>
                <div className="row-body">
                  <div className="row-title">
                    {op.label} <span className="muted">· {providerName[op.provider]}</span>
                  </div>
                  <code className="meta">{op.path}</code>
                  {op.reason && <p>{op.reason}</p>}
                  {op.preview && (
                    <details>
                      <summary>{tr("Ver contenido", "View content")}</summary>
                      <pre>{op.preview}</pre>
                    </details>
                  )}
                </div>
              </li>
            ))}
          </ul>
        )}
        {hidden > 0 && (
          <button type="button" className="quiet" onClick={() => setShowUnchanged(true)}>
            {tr("Mostrar ", "Show ")}{hidden}{tr(" sin cambios", " no changes")}
          </button>
        )}
      </Section>

      <Section title={tr("Validación", "Validation")}>
        <Findings findings={plan.findings} />
      </Section>
    </>
  );
}
