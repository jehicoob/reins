// Historial de versiones de la política corporativa: comparar, restaurar y exportar.
// Ver docs/spec/12-versionado.md.

import { save } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, DiffView, Empty, Section } from "../components";
import type { HistoryEntry, HistoryReason, VersionDiff } from "../types";
import { lang, tr } from "../i18n";

type Feedback = { tone: "success" | "danger"; text: string } | null;

const REASON: Record<HistoryReason, string> = {
  save: tr("guardada", "saved"),
  import: tr("importada", "imported"),
  restore: tr("restaurada", "restored"),
  snapshot: tr("estado previo", "previous state"),
};

const BUNDLE_FILTER = [{ name: tr("Paquete de Reins", "Reins package"), extensions: ["reins"] }];

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(lang(), { dateStyle: "medium", timeStyle: "short" });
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
      return tr(`Versión ${entry.version ?? entry.id} restaurada. Revisa «Cambios» para aplicarla en Claude Code y Codex.`, `Version ${entry.version ?? entry.id} restored. Review “Changes” to apply it in Claude Code and Codex.`);
    });
  }

  async function exportVersion(entry: HistoryEntry) {
    const file = await save({ defaultPath: tr(`politica-${entry.version ?? entry.id}.reins`, `policy-${entry.version ?? entry.id}.reins`), filters: BUNDLE_FILTER });
    if (!file) return;
    run(`export-${entry.id}`, async () => {
      const report = await api.exportPolicyVersion(entry.id, file);
      return [tr(`Paquete guardado en ${report.file}.`, `Package saved to ${report.file}.`), ...report.warnings].join(" ");
    });
  }

  if (error) return <Alert tone="danger">{tr("No se pudo leer el historial: ", "Could not read the history: ")}{error}</Alert>;
  if (!entries) return <Busy label={tr("Leyendo historial…", "Reading history…")} />;

  return (
    <Section title={tr(`Historial de la política (${entries.length})`, `Policy history (${entries.length})`)}>
      <p className="lead">
        {tr("Cada guardado, importación o restauración queda archivado con sus skills. Comparar muestra qué cambió desde esa versión hasta la actual.", "Every save, import or restore is archived with its skills. Comparing shows what changed from that version to the current one.")}
      </p>
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
      {entries.length === 0 ? (
        <Empty>{tr("Todavía no hay versiones archivadas. La primera se crea al guardar o importar la política.", "There are no archived versions yet. The first one is created when you save or import the policy.")}</Empty>
      ) : (
        <ul className="rows">
          {entries.map((entry, index) => (
            <li key={entry.id} className="row">
              {index === 0 ? <Badge tone="success">{tr("más reciente", "most recent")}</Badge> : <Badge>{REASON[entry.reason]}</Badge>}
              <div className="row-body">
                <div className="row-title">
                  {entry.version ? tr(`Versión ${entry.version}`, `Version ${entry.version}`) : tr("Sin versión", "No version")}{" "}
                  <span className="muted">
                    · {entry.name} · {when(entry.created_at)}
                  </span>
                </div>
                <p className="meta">
                  {REASON[entry.reason]}
                  {entry.source && tr(` desde ${entry.source}`, ` from ${entry.source}`)} · {entry.skills.length}{" "}
                  {entry.skills.length === 1 ? "skill" : "skills"} · <code>{entry.id}</code>
                </p>
                <div className="row-actions">
                  <button type="button" disabled={busy !== null} aria-expanded={open?.id === entry.id} onClick={() => compare(entry)}>
                    {open?.id === entry.id ? tr("Ocultar comparación", "Hide comparison") : tr("Comparar con la actual", "Compare with the current one")}
                  </button>
                  <button type="button" disabled={busy !== null} onClick={() => exportVersion(entry)}>
                    {tr("Exportar", "Export")}
                  </button>
                  {index > 0 &&
                    (confirm === entry.id ? (
                      <>
                        <button type="button" onClick={() => setConfirm(null)}>
                          {tr("Cancelar", "Cancel")}
                        </button>
                        <button type="button" className="danger" autoFocus onClick={() => restore(entry)}>
                          {tr("Confirmar restauración", "Confirm restore")}
                        </button>
                      </>
                    ) : (
                      <button type="button" disabled={busy !== null} onClick={() => setConfirm(entry.id)}>
                        {tr("Restaurar", "Restore")}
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
    [tr("Skills añadidas desde entonces", "Skills added since then"), diff.skills_added],
    [tr("Skills quitadas desde entonces", "Skills removed since then"), diff.skills_removed],
    [tr("Skills modificadas", "Modified skills"), diff.skills_changed],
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
