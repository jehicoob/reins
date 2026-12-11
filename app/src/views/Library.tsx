// Biblioteca: importar skills o plugins, revisar la cuarentena y decidir.

import { open } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { api, errorText, providerName } from "../api";
import { AgentPicker, Alert, Badge, Busy, DiffView, Empty, Section, TextField, type Tone } from "../components";
import type {
  ImportReport,
  ImportSource,
  LibraryIndex,
  ProfileSummary,
  Provider,
  QuarantineItem,
  Severity,
} from "../types";
import { FileBrowser } from "./LazyFileBrowser";
import { ImportSummary } from "./reports";

type SourceKind = ImportSource["kind"];
type Feedback = { tone: "success" | "danger"; text: string } | null;

const severityLabel: Record<Severity, string> = { block: "Bloquea", review: "Revisar", info: "Info" };
const severityTone: Record<Severity, Tone> = { block: "danger", review: "warning", info: "neutral" };

export function Library({
  attachTo,
  agents,
  onChanged,
}: {
  attachTo: string | null;
  agents: Provider[];
  onChanged: () => void;
}) {
  const [index, setIndex] = useState<LibraryIndex | null>(null);
  const [profiles, setProfiles] = useState<ProfileSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [browsing, setBrowsing] = useState<string | null>(null);
  const [root, setRoot] = useState<string | null>(null);

  const load = useCallback(() => {
    Promise.all([api.libraryIndex(), api.listProfiles()])
      .then(([idx, list]) => {
        setIndex(idx);
        setProfiles(list);
        setError(null);
      })
      .catch((err) => setError(errorText(err)));
  }, []);
  useEffect(load, [load]);

  const changed = () => {
    load();
    onChanged();
  };

  if (error) return <Alert tone="danger">No se pudo leer la biblioteca: {error}</Alert>;
  if (!index) return <Busy label="Leyendo biblioteca…" />;

  const skills = Object.values(index.skills);
  const browse = (scope: string, name: string) => {
    const key = `${scope}/${name}`;
    if (browsing === key) {
      setBrowsing(null);
      return;
    }
    api
      .skillLocation(name, null, scope === "corporate")
      .then((dir) => {
        setRoot(dir);
        setBrowsing(key);
      })
      .catch((err) => setFeedback({ tone: "danger", text: errorText(err) }));
  };
  const quarantine = Object.values(index.quarantine);

  return (
    <>
      <ImportPanel profiles={profiles} defaultAttach={attachTo} onDone={changed} />

      <Section title={`Cuarentena (${quarantine.length})`}>
        {quarantine.length === 0 ? (
          <Empty>No hay nada pendiente de revisión.</Empty>
        ) : (
          <ul className="rows">
            {quarantine.map((item) => (
              <QuarantineRow key={item.id} item={item} agents={agents} onChanged={changed} onFeedback={setFeedback} />
            ))}
          </ul>
        )}
        {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
      </Section>

      <Section title={`Skills aprobadas (${skills.length})`}>
        {skills.length === 0 ? (
          <Empty>La biblioteca está vacía. Importa una skill desde una carpeta, un .zip o una URL.</Empty>
        ) : (
          <ul className="rows">
            {skills.map((s) => (
              <li key={`${s.scope}/${s.name}`} className="row">
                {s.scope === "corporate" ? <Badge tone="accent">corporativa</Badge> : <Badge>personal</Badge>}
                <div className="row-body">
                  <div className="row-title">
                    {s.name}
                    {s.modified && <span className="muted"> · modificada</span>}
                  </div>
                  <p>{s.description}</p>
                  <p className="meta">{s.source}</p>
                  <div className="row-actions">
                    <button type="button" aria-expanded={browsing === `${s.scope}/${s.name}`} onClick={() => browse(s.scope, s.name)}>
                      {browsing === `${s.scope}/${s.name}` ? "Ocultar archivos" : "Ver archivos"}
                    </button>
                    {s.scope === "personal" && (
                      <button
                        type="button"
                        className="danger"
                        onClick={async () => {
                          try {
                            await api.removeSkill(s.name);
                            setFeedback({ tone: "success", text: `«${s.name}» eliminada de la biblioteca.` });
                            changed();
                          } catch (err) {
                            setFeedback({ tone: "danger", text: errorText(err) });
                          }
                        }}
                      >
                        Eliminar
                      </button>
                    )}
                  </div>
                  {browsing === `${s.scope}/${s.name}` && root && (
                    <FileBrowser root={root} title={s.name} onClose={() => setBrowsing(null)} />
                  )}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </>
  );
}

// ---------------------------------------------------------------- importación

function ImportPanel({
  profiles,
  defaultAttach,
  onDone,
}: {
  profiles: ProfileSummary[];
  defaultAttach: string | null;
  onDone: () => void;
}) {
  const [kind, setKind] = useState<SourceKind>("url");
  const [location, setLocation] = useState("");
  const [attach, setAttach] = useState<string>(defaultAttach ?? profiles.find((p) => p.active)?.id ?? "");
  const [replace, setReplace] = useState(false);
  const [rename, setRename] = useState("");
  const [corporate, setCorporate] = useState(false);
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!attach && profiles.length) setAttach(defaultAttach ?? profiles.find((p) => p.active)?.id ?? "");
  }, [profiles, defaultAttach, attach]);

  async function pick() {
    const chosen = await open({
      multiple: false,
      directory: kind === "folder",
      filters: kind === "zip" ? [{ name: "Archivo ZIP", extensions: ["zip"] }] : undefined,
    });
    if (typeof chosen === "string") setLocation(chosen);
  }

  async function run() {
    const source: ImportSource =
      kind === "url" ? { kind, url: location.trim() } : { kind, path: location.trim() };
    setRunning(true);
    setError(null);
    setReport(null);
    try {
      setReport(
        await api.importSkills(source, {
          scope: corporate ? "corporate" : "personal",
          attach_to: corporate ? "@policy" : attach || null,
          on_conflict: replace ? "replace" : "keep",
          rename: rename.trim() || null,
        }),
      );
      onDone();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(false);
    }
  }

  return (
    <Section title="Importar skills o plugins">
      <p className="lead">
        Todo lo que importes pasa por las reglas de seguridad y, si lo activas en «Ajustes», por la revisión de un agente. Lo dudoso
        queda en cuarentena hasta que decidas.
      </p>
      <div className="segmented" role="radiogroup" aria-label="Origen">
        {(
          [
            ["url", "URL o GitHub"],
            ["folder", "Carpeta"],
            ["zip", "Archivo .zip"],
          ] as [SourceKind, string][]
        ).map(([value, label]) => (
          <button
            key={value}
            type="button"
            role="radio"
            aria-checked={kind === value}
            onClick={() => {
              setKind(value);
              setLocation("");
            }}
          >
            {label}
          </button>
        ))}
      </div>
      {kind === "url" ? (
        <TextField
          label="Dirección"
          placeholder="https://github.com/organizacion/repositorio/tree/main/skills/nombre"
          hint="Un repositorio o carpeta de GitHub, un .zip o un SKILL.md accesible por https."
          value={location}
          onChange={setLocation}
        />
      ) : (
        <div className="inline-form">
          <TextField label={kind === "folder" ? "Carpeta" : "Archivo"} mono value={location} onChange={setLocation} />
          <button type="button" onClick={pick}>
            Elegir…
          </button>
        </div>
      )}
      <label className="check">
        <input type="checkbox" checked={corporate} onChange={(e) => setCorporate(e.target.checked)} />
        Importar para la política corporativa (biblioteca corporativa)
      </label>
      <div className="grid-2">
        <label className="field">
          <span>Añadir al perfil</span>
          <select value={attach} disabled={corporate} onChange={(e) => setAttach(e.target.value)}>
            <option value="">No añadir (solo biblioteca)</option>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <TextField label="Nombre nuevo (opcional)" value={rename} onChange={setRename} hint="Solo si importas una única skill." />
      </div>
      <label className="check">
        <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} />
        Reemplazar si ya existe una skill con el mismo nombre
      </label>
      <div className="row-actions">
        <button type="button" className="primary" onClick={run} disabled={running || !location.trim()}>
          {running ? "Importando…" : "Importar"}
        </button>
      </div>
      {running && <Busy label="Descargando y analizando…" />}
      {error && <Alert tone="danger">{error}</Alert>}
      {report && (
        <Alert tone={report.quarantined.length > 0 ? "warning" : "success"}>
          <ImportSummary report={report} />
        </Alert>
      )}
    </Section>
  );
}

// ---------------------------------------------------------------- cuarentena

function QuarantineRow({
  item,
  agents,
  onChanged,
  onFeedback,
}: {
  item: QuarantineItem;
  agents: Provider[];
  onChanged: () => void;
  onFeedback: (f: Feedback) => void;
}) {
  const [agent, setAgent] = useState<Provider | null>(agents[0] ?? null);
  const [goal, setGoal] = useState("");
  const [running, setRunning] = useState<"review" | "clean" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmReject, setConfirmReject] = useState(false);
  const [root, setRoot] = useState<string | null>(null);
  const toggleFiles = () => {
    if (root) {
      setRoot(null);
      return;
    }
    api
      .quarantineLocation(item.id)
      .then(setRoot)
      .catch((err) => setError(errorText(err)));
  };
  const important = item.findings.filter((f) => f.severity !== "info");
  const blocking = item.findings.some((f) => f.severity === "block");

  async function act(kind: "review" | "clean") {
    if (!agent) return;
    setRunning(kind);
    setError(null);
    try {
      if (kind === "review") await api.review(item.id, agent);
      else await api.proposeCleanup(item.id, agent, goal);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(null);
    }
  }

  async function decide(action: () => Promise<unknown>, text: string) {
    try {
      await action();
      onFeedback({ tone: "success", text });
      onChanged();
    } catch (err) {
      setError(errorText(err));
    }
  }

  return (
    <li className="row">
      <Badge tone={blocking ? "danger" : "warning"}>{blocking ? "bloqueada" : "a revisar"}</Badge>
      <div className="row-body">
        <div className="row-title">
          {item.name}
          {item.modified && <span className="muted"> · modificada</span>}
        </div>
        <p>{item.description}</p>
        <p className="meta">{item.source}</p>
        <div className="row-actions">
          <button type="button" aria-expanded={root !== null} onClick={toggleFiles}>
            {root ? "Ocultar archivos" : "Ver archivos"}
          </button>
        </div>
        {root && <FileBrowser root={root} title={item.name} onClose={() => setRoot(null)} />}

        <details open={important.length <= 6}>
          <summary>
            {important.length} hallazgos que requieren decisión
            {item.findings.length > important.length ? ` (+${item.findings.length - important.length} informativos)` : ""}
          </summary>
          <ul className="findings">
            {item.findings.map((f, i) => (
              <li key={i}>
                <Badge tone={severityTone[f.severity]}>{severityLabel[f.severity]}</Badge>
                <span>
                  <code>
                    {f.file}
                    {f.line ? `:${f.line}` : ""}
                  </code>{" "}
                  {f.message}
                  {f.excerpt && <code className="excerpt">{f.excerpt}</code>}
                </span>
              </li>
            ))}
          </ul>
        </details>

        {item.review && (
          <div className="review">
            <p>
              <strong>Opinión de {providerName[item.review.agent]}:</strong>{" "}
              {item.review.recommendation === "approve"
                ? "aprobar"
                : item.review.recommendation === "reject"
                  ? "rechazar"
                  : "revisar"}
              {item.review.telemetry && " · detecta telemetría"}
              {item.review.network && " · hace llamadas de red"}
            </p>
            <p>{item.review.summary}</p>
            {item.review.risks.length > 0 && (
              <ul>
                {item.review.risks.map((r, i) => (
                  <li key={i}>
                    [{r.severity}] <code>{r.file}</code>: {r.description}
                  </li>
                ))}
              </ul>
            )}
            <p className="hint">La opinión del agente es orientativa: el contenido revisado podría intentar engañarlo.</p>
          </div>
        )}

        {item.cleanup ? (
          <div className="review">
            <p>
              <strong>Limpieza propuesta por {providerName[item.cleanup.agent]}:</strong> {item.cleanup.explanation}
            </p>
            {item.cleanup.changes.map((c) => (
              <div key={c.path}>
                <p className="meta">
                  {c.after === null ? "Eliminar" : c.before === null ? "Crear" : "Modificar"} <code>{c.path}</code>
                </p>
                <DiffView lines={c.diff} />
              </div>
            ))}
            <div className="row-actions">
              <button type="button" onClick={() => decide(() => api.discardCleanup(item.id), "Propuesta descartada.")}>
                Descartar propuesta
              </button>
              <button
                type="button"
                className="primary"
                onClick={() =>
                  decide(() => api.acceptCleanup(item.id), "Limpieza aplicada y analizada de nuevo. Revisa el resultado y apruébala si es correcto.")
                }
              >
                Aplicar limpieza
              </button>
            </div>
          </div>
        ) : (
          <div className="agent-actions">
            <AgentPicker value={agent} onChange={setAgent} available={agents} />
            <TextField
              label="Qué limpiar (opcional)"
              placeholder="Por defecto: quitar telemetría, red innecesaria y comportamientos peligrosos"
              value={goal}
              onChange={setGoal}
            />
            <div className="row-actions">
              <button type="button" disabled={!agent || running !== null} onClick={() => act("review")}>
                {running === "review" ? "Revisando…" : "Revisar con agente"}
              </button>
              <button type="button" disabled={!agent || running !== null} onClick={() => act("clean")}>
                {running === "clean" ? "Preparando propuesta…" : "Limpiar con agente"}
              </button>
              {running && (
                <button type="button" onClick={() => api.cancelAgent()}>
                  Cancelar
                </button>
              )}
            </div>
          </div>
        )}

        {error && <Alert tone="danger">{error}</Alert>}

        <div className="row-actions decision">
          {confirmReject ? (
            <>
              <button type="button" onClick={() => setConfirmReject(false)}>
                Cancelar
              </button>
              <button
                type="button"
                className="danger"
                autoFocus
                onClick={() => decide(() => api.reject(item.id), `«${item.name}» rechazada y borrada.`)}
              >
                Confirmar rechazo
              </button>
            </>
          ) : (
            <button type="button" className="danger" onClick={() => setConfirmReject(true)}>
              Rechazar
            </button>
          )}
          <button
            type="button"
            className="primary"
            onClick={() =>
              decide(
                () => api.approve(item.id, false),
                `«${item.name}» aprobada e instalada en la biblioteca${item.attach_to ? " y añadida al perfil" : ""}.`,
              )
            }
          >
            Aprobar e instalar
          </button>
        </div>
      </div>
    </li>
  );
}
