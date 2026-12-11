// Historial de versiones de la política corporativa: comparar, restaurar y exportar.
// Ver docs/spec/12-versionado.md.

import { save } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, DiffView, Empty, Section } from "../components";
import type { HistoryEntry, HistoryReason, VersionDiff } from "../types";

type Feedback = { tone: "success" | "danger"; text: string } | null;

const REASON: Record<HistoryReason, string> = {
  save: "guardada",
  import: "importada",
  restore: "restaurada",
  snapshot: "estado previo",
};

const BUNDLE_FILTER = [{ name: "Paquete de Reins", extensions: ["reins"] }];

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString("es", { dateStyle: "medium", timeStyle: "short" });
}

/** `revision` cambia cuando la política se guarda o importa fuera de este componente. */
export function PolicyHistory({ revision, onChanged }: { revision: unknown; onChanged: () => void }) {
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [open, setOpen] = useState<{ id: string; diff: VersionDiff } | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);

  const load = useCallback(() => {
    api
      .policyHistory()
      .then((list) => {
        setEntries(list);
        setError(null);
      })
      .catch((err) => setError(errorText(err)));
  }, []);

  useEffect(load, [load, revision]);

  async function run(label: string, action: () => Promise<string | null>) {
    setBusy(label);
    setFeedback(null);
    try {
      const text = await action();
      if (text) setFeedback({ tone: "success", text });
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    } finally {
      setBusy(null);
    }
  }

  function compare(entry: HistoryEntry) {
    if (open?.id === entry.id) {
      setOpen(null);
      return;
    }
    run(`diff-${entry.id}`, async () => {
      setOpen({ id: entry.id, diff: await api.policyDiff(entry.id) });
      return null;
    });
  }

  function restore(entry: HistoryEntry) {
    setConfirm(null);
    run(`restore-${entry.id}`, async () => {
      await api.restorePolicy(entry.id);
      setOpen(null);
      load();
      onChanged();
      return `Versión ${entry.version ?? entry.id} restaurada. Revisa «Cambios» para aplicarla en Claude Code y Codex.`;
    });
  }

  async function exportVersion(entry: HistoryEntry) {
    const file = await save({ defaultPath: `politica-${entry.version ?? entry.id}.reins`, filters: BUNDLE_FILTER });
    if (!file) return;
    run(`export-${entry.id}`, async () => {
      const report = await api.exportPolicyVersion(entry.id, file);
      return [`Paquete guardado en ${report.file}.`, ...report.warnings].join(" ");
    });
  }

  if (error) return <Alert tone="danger">No se pudo leer el historial: {error}</Alert>;
  if (!entries) return <Busy label="Leyendo historial…" />;

  return (
    <Section title={`Historial de la política (${entries.length})`}>
      <p className="lead">
        Cada guardado, importación o restauración queda archivado con sus skills. Comparar muestra qué cambió desde esa
        versión hasta la actual.
      </p>
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
      {entries.length === 0 ? (
        <Empty>Todavía no hay versiones archivadas. La primera se crea al guardar o importar la política.</Empty>
      ) : (
        <ul className="rows">
          {entries.map((entry, index) => (
            <li key={entry.id} className="row">
              {index === 0 ? <Badge tone="success">más reciente</Badge> : <Badge>{REASON[entry.reason]}</Badge>}
              <div className="row-body">
                <div className="row-title">
                  {entry.version ? `Versión ${entry.version}` : "Sin versión"}{" "}
                  <span className="muted">
                    · {entry.name} · {when(entry.created_at)}
                  </span>
                </div>
                <p className="meta">
                  {REASON[entry.reason]}
                  {entry.source && ` desde ${entry.source}`} · {entry.skills.length}{" "}
                  {entry.skills.length === 1 ? "skill" : "skills"} · <code>{entry.id}</code>
                </p>
                <div className="row-actions">
                  <button type="button" disabled={busy !== null} aria-expanded={open?.id === entry.id} onClick={() => compare(entry)}>
                    {open?.id === entry.id ? "Ocultar comparación" : "Comparar con la actual"}
                  </button>
                  <button type="button" disabled={busy !== null} onClick={() => exportVersion(entry)}>
                    Exportar
                  </button>
                  {index > 0 &&
                    (confirm === entry.id ? (
                      <>
                        <button type="button" onClick={() => setConfirm(null)}>
                          Cancelar
                        </button>
                        <button type="button" className="danger" autoFocus onClick={() => restore(entry)}>
                          Confirmar restauración
                        </button>
                      </>
                    ) : (
                      <button type="button" disabled={busy !== null} onClick={() => setConfirm(entry.id)}>
                        Restaurar
                      </button>
                    ))}
                </div>
                {open?.id === entry.id && <DiffDetails diff={open.diff} />}
              </div>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

function DiffDetails({ diff }: { diff: VersionDiff }) {
  const skills: [string, string[]][] = [
    ["Skills añadidas desde entonces", diff.skills_added],
    ["Skills quitadas desde entonces", diff.skills_removed],
    ["Skills modificadas", diff.skills_changed],
  ];
  return (
    <>
      <DiffView lines={diff.lines} />
      {skills
        .filter(([, names]) => names.length > 0)
        .map(([label, names]) => (
          <p key={label}>
            {label}: <code>{names.join(", ")}</code>
          </p>
        ))}
    </>
  );
}
