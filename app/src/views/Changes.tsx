// Cambios: plan por provider, aplicación con confirmación y reversión.

import { useCallback, useEffect, useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Badge, Busy, Empty, Findings, Section, count, type Tone } from "../components";
import type { OpKind, Plan } from "../types";

const opLabel: Record<OpKind, string> = {
  create: "crear",
  update: "actualizar",
  unchanged: "sin cambios",
  remove: "quitar",
  conflict: "conflicto",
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
        setResult({ tone: "success", text: `Aplicado: ${count(report.applied, "cambio", "cambios")}. Respaldo ${report.backup ?? "—"}.` });
      } else {
        const report = await api.rollback();
        setResult({ tone: "success", text: `Revertido el respaldo ${report.backup} (${count(report.restored.length, "archivo", "archivos")}).` });
      }
      onApplied();
      load();
    } catch (err) {
      setResult({ tone: "danger", text: errorText(err) });
    } finally {
      setRunning(null);
    }
  }

  if (error) return <Alert tone="danger">No se pudo calcular el plan: {error}</Alert>;
  if (!plan) return <Busy label="Calculando cambios…" />;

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
              Recalcular
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => setConfirming("rollback")}
              disabled={running !== null}
            >
              Revertir última aplicación
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => setConfirming("apply")}
              disabled={!canApply || running !== null}
            >
              {running === "apply" ? "Aplicando…" : `Aplicar ${count(changes, "cambio", "cambios")}`}
            </button>
          </>
        }
      >
        {confirming && (
          <div className="confirm" role="group" aria-label="Confirmación">
            <p>
              {confirming === "apply"
                ? `Se modificarán ${count(changes, "destino", "destinos")}. Antes se guarda un respaldo para poder revertir.`
                : "Se restaurarán los archivos del último respaldo. Si alguno cambió después, no se tocará nada."}
            </p>
            <div className="confirm-actions">
              <button type="button" onClick={() => setConfirming(null)}>
                Cancelar
              </button>
              <button type="button" className="primary" onClick={() => run(confirming)} autoFocus>
                Confirmar
              </button>
            </div>
          </div>
        )}
        {running === "rollback" && <Busy label="Revirtiendo…" />}
        {result && <Alert tone={result.tone}>{result.text}</Alert>}
        {(conflicts > 0 || errors > 0) && (
          <Alert tone="warning">
            No se puede aplicar: {count(conflicts, "conflicto", "conflictos")} y {count(errors, "error", "errores")}. Resuélvelos o quita esos elementos de la capa.
          </Alert>
        )}

        {plan.ops.length === 0 ? (
          <Empty>Sin operaciones: no hay nada declarado ni gestionado por Reins.</Empty>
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
                      <summary>Ver contenido</summary>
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
            Mostrar {hidden} sin cambios
          </button>
        )}
      </Section>

      <Section title="Validación">
        <Findings findings={plan.findings} />
      </Section>
    </>
  );
}
