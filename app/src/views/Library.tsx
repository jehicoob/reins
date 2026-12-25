// Biblioteca: importar skills o plugins, revisar la cuarentena y decidir.

import { open } from "../dialogs";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText, providerName } from "../api";
import { AgentPicker, Alert, Badge, Busy, ConfirmButton, DiffView, Empty, Section, Tabs, TextField, count, tildePath, type Tone } from "../components";
import type {
  AgentReview,
  FileChange,
  ImportAction,
  ImportOptions,
  ImportReport,
  ImportSource,
  LibraryIndex,
  LibrarySkill,
  ProfileSummary,
  Provider,
  QuarantineItem,
  ReviewerChoice,
  UpdateReport,
  UpdateStatus,
} from "../types";
import { FileBrowser } from "./LazyFileBrowser";
import { FindingGroups, ImportSummary, PartDetails, groupFindings, provenanceText } from "./reports";

type LibraryTab = "quarantine" | "approved" | "import";
type SourceKind = ImportSource["kind"];
type Feedback = { tone: "success" | "warning" | "danger"; text: string } | null;

const actionLabel: Record<ImportAction, string> = { installed: "se instala", quarantined: "cuarentena", skipped: "se omite" };
const actionTone: Record<ImportAction, Tone> = { installed: "success", quarantined: "warning", skipped: "neutral" };

/** Abre la Biblioteca en «Importar». */
export const IMPORT_FOCUS = "@import";

export function Library({
  attachTo,
  agents,
  focus = null,
  onChanged,
}: {
  attachTo: string | null;
  agents: Provider[];
  /** Skill en cuarentena que se quiere revisar, o `IMPORT_FOCUS`. */
  focus?: string | null;
  onChanged: () => void;
}) {
  // El revisor lo elige el núcleo, igual que al importar (spec 24, 4.8).
  const [reviewer, setReviewer] = useState<ReviewerChoice | null>(null);
  useEffect(() => {
    api.reviewerChoice().then(setReviewer).catch(() => setReviewer({ agent: null, locked: false, missing: null }));
  }, []);
  const [index, setIndex] = useState<LibraryIndex | null>(null);
  const [profiles, setProfiles] = useState<ProfileSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [browsing, setBrowsing] = useState<string | null>(null);
  const [root, setRoot] = useState<string | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [updates, setUpdates] = useState<UpdateStatus[] | null>(null);
  const [checking, setChecking] = useState(false);
  // Sin elegir pestaña: la cuarentena si hay algo pendiente al abrir; si no, las aprobadas.
  const [tab, setTab] = useState<LibraryTab | null>(focus === IMPORT_FOCUS ? "import" : focus ? "quarantine" : null);

  const load = useCallback(() => {
    Promise.all([api.libraryIndex(), api.listProfiles()])
      .then(([idx, list]) => {
        setIndex(idx);
        setProfiles(list);
        setTab((t) => t ?? (Object.keys(idx.quarantine).length > 0 ? "quarantine" : "approved"));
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
  if (!index || !tab || !reviewer) return <Busy label="Leyendo biblioteca…" />;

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
  const chosen = quarantine.filter((q) => selected.includes(q.id));
  const tracked = skills.some((s) => s.origin);

  async function checkUpdates() {
    setChecking(true);
    try {
      setUpdates(await api.outdatedSkills());
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    } finally {
      setChecking(false);
    }
  }

  return (
    <>
      <Tabs
        idPrefix="lib"
        label="Biblioteca"
        tabs={[
          { id: "quarantine", label: `Cuarentena · ${quarantine.length}` },
          { id: "approved", label: `Aprobadas · ${skills.length}` },
          { id: "import", label: "Importar" },
        ]}
        current={tab}
        onChange={(id) => {
          setTab(id);
          setFeedback(null);
        }}
      />
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}

      {/* Los paneles siguen montados: cambiar de pestaña no pierde una vista previa a medias. */}
      <div role="tabpanel" id="lib-import" aria-labelledby="lib-tab-import" hidden={tab !== "import"}>
        <ImportPanel
          profiles={profiles}
          defaultAttach={attachTo}
          onDone={(report) => {
            const held = report.quarantined.length;
            if (held > 0) {
              setTab("quarantine");
              setFeedback({ tone: "warning", text: `${count(held, "skill importada espera", "skills importadas esperan")} tu decisión.` });
            }
            changed();
          }}
        />
      </div>

      <div role="tabpanel" id="lib-quarantine" aria-labelledby="lib-tab-quarantine" hidden={tab !== "quarantine"}>
        {quarantine.length === 0 ? (
          <Empty>No hay nada pendiente de revisión.</Empty>
        ) : (
          <>
            {quarantine.length > 1 && (
              <ApproveSelected
                chosen={chosen}
                reviewer={reviewer}
                agents={agents}
                onReviewed={changed}
                onFeedback={setFeedback}
                total={quarantine.length}
                onSelectAll={(all) => setSelected(all ? quarantine.map((q) => q.id) : [])}
                onDone={(result) => {
                  setFeedback(result);
                  setSelected([]);
                  changed();
                }}
              />
            )}
            <ul className="rows">
              {quarantine.map((item) => (
                <QuarantineRow
                  key={item.id}
                  item={item}
                  agents={agents}
                  reviewer={reviewer}
                  focused={item.name === focus}
                  selected={quarantine.length > 1 ? selected.includes(item.id) : null}
                  onSelect={(on) => setSelected((ids) => (on ? [...ids, item.id] : ids.filter((id) => id !== item.id)))}
                  onChanged={changed}
                  onFeedback={setFeedback}
                />
              ))}
            </ul>
          </>
        )}
      </div>

      <div role="tabpanel" id="lib-approved" aria-labelledby="lib-tab-approved" hidden={tab !== "approved"}>
        {tracked && (
          <div className="row-actions">
            <button type="button" onClick={checkUpdates} disabled={checking}>
              {checking ? "Consultando GitHub…" : "Buscar versiones nuevas"}
            </button>
          </div>
        )}
        {updates && <UpdatesSummary updates={updates} />}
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
                  <p className="meta">{tildePath(s.source)}</p>
                  <p className="meta">{provenanceText(s)}</p>
                  {index.approvals?.[`${s.scope}/${s.name}`]?.reason && (
                    <p className="meta">Aprobada: {index.approvals[`${s.scope}/${s.name}`].reason}</p>
                  )}
                  {updates?.some((u) => u.name === s.name && u.scope === s.scope && u.state === "outdated") && (
                    <UpdatePanel
                      skill={s}
                      agents={agents}
                      reviewer={reviewer}
                      onDone={(text) => {
                        setFeedback({ tone: "success", text });
                        setUpdates((list) => list && list.filter((u) => u.name !== s.name || u.scope !== s.scope));
                        changed();
                      }}
                    />
                  )}
                  <div className="row-actions">
                    <button type="button" aria-expanded={browsing === `${s.scope}/${s.name}`} onClick={() => browse(s.scope, s.name)}>
                      {browsing === `${s.scope}/${s.name}` ? "Ocultar archivos" : "Ver archivos"}
                    </button>
                    {s.scope === "personal" && (
                      <ConfirmButton
                        label="Eliminar"
                        confirmLabel="Eliminar skill"
                        detail="Se borra de la biblioteca."
                        onConfirm={async () => {
                          try {
                            await api.removeSkill(s.name);
                            setFeedback({ tone: "success", text: `«${s.name}» eliminada de la biblioteca.` });
                            changed();
                          } catch (err) {
                            setFeedback({ tone: "danger", text: errorText(err) });
                          }
                        }}
                      />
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
      </div>
    </>
  );
}

// ---------------------------------------------------------------- versiones nuevas

/** Resultado de consultar GitHub, incluido lo que no se pudo comprobar. */
function UpdatesSummary({ updates }: { updates: UpdateStatus[] }) {
  const outdated = updates.filter((u) => u.state === "outdated").length;
  const unknown = updates.filter((u) => u.state === "unknown");
  return (
    <Alert tone={unknown.length > 0 ? "warning" : "success"}>
      <p>{outdated > 0 ? `${count(outdated, "skill tiene", "skills tienen")} versión nueva.` : "No hay versiones nuevas."}</p>
      {unknown.map((u) => (
        <p key={`${u.scope}/${u.name}`}>
          «{u.name}» no se pudo comprobar: {u.detail}.
        </p>
      ))}
    </Alert>
  );
}

/** Cambios de unos archivos. Un archivo enorme no trae su diferencia. */
function FileChanges({ changes }: { changes: FileChange[] }) {
  return changes.map((c) => (
    <div key={c.path}>
      <p className="meta">
        {c.after === null ? "Eliminar" : c.before === null ? "Crear" : "Modificar"} <code>{c.path}</code>
      </p>
      {c.diff.length > 0 ? <DiffView lines={c.diff} /> : <p className="hint">Vacío o demasiado grande para mostrar la diferencia.</p>}
    </div>
  ));
}

/** Enseña los cambios de la versión nueva antes de instalarla. */
function UpdatePanel({ skill, agents, reviewer, onDone }: { skill: LibrarySkill; agents: Provider[]; reviewer: ReviewerChoice; onDone: (text: string) => void }) {
  const [agent, setAgent] = useState<Provider | null>(reviewer.agent);
  const [explaining, setExplaining] = useState(false);
  const [summary, setSummary] = useState<AgentReview | null>(null);

  /** Informe sobre el mismo commit que se enseñó: ni instala ni combina. */
  async function explain() {
    if (!agent || !report?.to) return;
    setExplaining(true);
    setError(null);
    try {
      setSummary(await api.explainUpdate(skill.scope, skill.name, report.to, agent));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setExplaining(false);
    }
  }

  const [report, setReport] = useState<UpdateReport | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function run(mode: "preview" | "apply" | "discard") {
    setRunning(true);
    setError(null);
    try {
      const result = await api.updateSkill(skill.scope, skill.name, mode, report?.to ?? null);
      if (mode === "preview") setReport(result);
      else if (result.action === "quarantined")
        onDone(`La versión nueva de «${skill.name}» está en cuarentena; la instalada sigue en uso.`);
      else onDone(`«${skill.name}» actualizada.`);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="review">
      <p>
        <Badge tone="accent">versión nueva</Badge>
        {report && ` ${count(report.changes.length, "archivo cambia", "archivos cambian")}`}
      </p>
      {report && (
        <>
          <FileChanges changes={report.changes} />
          {report.findings.length > 0 && <FindingGroups groups={report.findings} />}
          {report.notes.map((n) => (
            <p key={n} className="muted">
              {n}
            </p>
          ))}
          {report.action === "quarantined" && (
            <p className="hint">Tiene hallazgos nuevos: quedará en cuarentena y la instalada seguirá en uso hasta que la apruebes.</p>
          )}
          {report.local_changes && (
            <Alert tone="warning">Tu copia tiene cambios propios. Al actualizar se pierden: arriba aparecen como líneas eliminadas.</Alert>
          )}
        </>
      )}
      {summary && <ReviewReport review={summary} title="Resumen de" />}
      {report?.to && (
        <div className="row-actions">
          <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
          <button type="button" disabled={!agent || explaining || running} onClick={() => void explain()}>
            {explaining ? "Resumiendo…" : "Resumir cambios con agente"}
          </button>
          {explaining && (
            <button type="button" onClick={() => api.cancelAgent()}>
              Cancelar
            </button>
          )}
        </div>
      )}
      {error && <Alert tone="danger">{error}</Alert>}
      <div className="row-actions">
        {report ? (
          <button
            type="button"
            className={report.local_changes ? "danger" : "primary"}
            disabled={running || explaining}
            onClick={() => run(report.local_changes ? "discard" : "apply")}
          >
            {running ? "Actualizando…" : report.local_changes ? "Actualizar y perder mis cambios" : "Actualizar"}
          </button>
        ) : (
          <button type="button" disabled={running} onClick={() => run("preview")}>
            {running ? "Descargando…" : "Ver cambios"}
          </button>
        )}
      </div>
    </div>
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
  onDone: (report: ImportReport) => void;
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
  const [preview, setPreview] = useState<ImportReport | null>(null);
  const [excluded, setExcluded] = useState<string[]>([]);
  const [skillsOnly, setSkillsOnly] = useState(false);

  // La vista previa solo vale para el origen y las opciones con los que se calculó.
  useEffect(() => {
    setPreview(null);
    setExcluded([]);
  }, [kind, location, attach, replace, rename, corporate, skillsOnly]);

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

  async function run(dryRun: boolean) {
    const source: ImportSource =
      kind === "url" ? { kind, url: location.trim() } : { kind, path: location.trim() };
    const options: ImportOptions = {
      scope: corporate ? "corporate" : "personal",
      attach_to: corporate ? "@policy" : attach || null,
      on_conflict: replace ? "replace" : "keep",
      rename: rename.trim() || null,
      dry_run: dryRun,
      skills_only: skillsOnly,
      expected_sha256: dryRun ? null : preview?.content_sha256,
      // Con todo elegido no se filtra: así la raíz (ruta vacía) también vale.
      only: excluded.length > 0 && preview ? included.map((i) => i.path) : [],
    };
    setRunning(true);
    setError(null);
    setReport(null);
    try {
      const result = await api.importSkills(source, options);
      if (dryRun) setPreview(result);
      else {
        setReport(result);
        setPreview(null);
        setExcluded([]);
        onDone(result);
      }
    } catch (err) {
      setError(errorText(err));
      // Puede haber cambiado el origen: lo que se enseñó ya no vale.
      setPreview(null);
    } finally {
      setRunning(false);
    }
  }

  const included = preview?.items.filter((i) => !excluded.includes(i.path)) ?? [];
  const changedOptions = [rename.trim() !== "", replace, skillsOnly, corporate].filter(Boolean).length;
  const nothing = preview !== null && preview.items.length > 0 && included.length === 0;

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
      <details className="more">
        <summary>Más opciones{changedOptions > 0 && ` (${changedOptions} en uso)`}</summary>
        <div className="more-body">
          <TextField label="Nombre nuevo (opcional)" value={rename} onChange={setRename} hint="Solo si importas una única skill." />
          <label className="check">
            <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} />
            Reemplazar si ya existe una skill con el mismo nombre
          </label>
          <label className="check">
            <input type="checkbox" checked={skillsOnly} onChange={(e) => setSkillsOnly(e.target.checked)} />
            Solo skills: no añadir los subagentes ni los MCP de los plugins
          </label>
          <label className="check">
            <input type="checkbox" checked={corporate} onChange={(e) => setCorporate(e.target.checked)} />
            Importar para la política corporativa (biblioteca corporativa)
          </label>
        </div>
      </details>
      <div className="row-actions">
        <button type="button" onClick={() => run(true)} disabled={running || !location.trim() || preview !== null}>
          Ver qué trae
        </button>
        <button type="button" className="primary" onClick={() => run(false)} disabled={running || !location.trim() || nothing}>
          {preview && preview.items.length > 0 ? `Importar ${count(included.length, "skill", "skills")}` : "Importar"}
        </button>
      </div>
      {running && <Busy label="Descargando y analizando…" />}
      {preview && (
        <ImportPreview
          preview={preview}
          excluded={excluded}
          onToggle={(path, on) => setExcluded((list) => (on ? list.filter((p) => p !== path) : [...list, path]))}
        />
      )}
      {error && <Alert tone="danger">{error}</Alert>}
      {report && (
        <Alert tone={report.quarantined.length > 0 ? "warning" : "success"}>
          <ImportSummary report={report} />
        </Alert>
      )}
    </Section>
  );
}

/** Lo que traería una importación, sin haber escrito nada; permite dejar skills fuera. */
function ImportPreview({
  preview,
  excluded,
  onToggle,
}: {
  preview: ImportReport;
  excluded: string[];
  onToggle: (path: string, on: boolean) => void;
}) {
  return (
    <div className="review">
      <p>
        <strong>Vista previa.</strong> No se ha escrito nada. Desmarca lo que no quieras traer.
      </p>
      <ul className="rows">
        {preview.items.map((item) => (
          <li key={item.path} className="row">
            <Badge tone={actionTone[item.action]}>{actionLabel[item.action]}</Badge>
            <div className="row-body">
              <label className="check row-title">
                <input
                  type="checkbox"
                  checked={!excluded.includes(item.path)}
                  onChange={(e) => onToggle(item.path, e.target.checked)}
                />
                {item.name}
              </label>
              <p className="meta">
                {[item.license ? `Licencia ${item.license}` : "Sin licencia conocida", item.plugin && `plugin ${item.plugin}`, item.path]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
              {item.reason && <p>{item.reason}</p>}
              {item.findings.length > 0 && (
                <details>
                  <summary>{count(item.findings.length, "hallazgo", "hallazgos")}</summary>
                  <FindingGroups groups={item.findings} />
                </details>
              )}
            </div>
          </li>
        ))}
      </ul>
      {preview.agents_added.length > 0 && <p>Subagentes que se añadirían: {preview.agents_added.join(", ")}.</p>}
      {preview.mcp_added.length > 0 && <p>Servidores MCP que se añadirían: {preview.mcp_added.join(", ")}.</p>}
      <PartDetails details={preview.details} />
      {preview.notes.map((n) => (
        <p key={n} className="muted">
          {n}
        </p>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------- cuarentena

/** Elección del agente que revisa: la fija la política o la propone el núcleo. */
function ReviewerPicker({ value, onChange, agents, reviewer }: { value: Provider | null; onChange: (p: Provider) => void; agents: Provider[]; reviewer: ReviewerChoice }) {
  if (reviewer.missing)
    return (
      <p className="hint">
        La política fija {providerName[reviewer.missing]} como revisor y no está instalado. Reins no lo cambia por otro: instálalo o revísala a mano.
      </p>
    );
  if (reviewer.locked && reviewer.agent) return <p className="hint">Revisa {providerName[reviewer.agent]}: lo fija la política.</p>;
  return <AgentPicker value={value} onChange={onChange} available={agents} />;
}

/** Opinión de un agente: orientativa, nunca decide. */
function ReviewReport({ review, title }: { review: AgentReview; title: string }) {
  return (
    <div className="review">
      <p>
        <strong>
          {title} {providerName[review.agent]}:
        </strong>{" "}
        {review.recommendation === "approve" ? "aprobar" : review.recommendation === "reject" ? "rechazar" : "revisar"}
        {review.telemetry && " · detecta telemetría"}
        {review.network && " · hace llamadas de red"}
      </p>
      <p>{review.summary}</p>
      {review.risks.length > 0 && (
        <ul>
          {review.risks.map((r, i) => (
            <li key={i}>
              [{r.severity}] <code>{r.file}</code>: {r.description}
            </li>
          ))}
        </ul>
      )}
      <p className="hint">La opinión del agente es orientativa: el contenido revisado podría intentar engañarlo.</p>
    </div>
  );
}

/** Revisa con agente las elegidas, una por una: se puede cancelar sin perder lo revisado y un
 * fallo no detiene las demás (spec 24, 4.8). */
function ReviewSelected({ chosen, reviewer, agents, disabled, onReviewed, onDone }: { chosen: QuarantineItem[]; reviewer: ReviewerChoice; agents: Provider[]; disabled: boolean; onReviewed: () => void; onDone: (result: Feedback) => void }) {
  const [agent, setAgent] = useState<Provider | null>(reviewer.agent);
  const [progress, setProgress] = useState<{ at: number; total: number; name: string } | null>(null);
  const cancelled = useRef(false);

  // Cerrar la Biblioteca detiene el lote: no quedan llamadas que nadie ve.
  useEffect(() => {
    cancelled.current = false;
    return () => {
      cancelled.current = true;
    };
  }, []);

  async function reviewAll() {
    if (!agent) return;
    cancelled.current = false;
    const list = [...chosen];
    const failed: string[] = [];
    let reviewed = 0;
    for (const [i, item] of list.entries()) {
      if (cancelled.current) break;
      setProgress({ at: i + 1, total: list.length, name: item.name });
      try {
        await api.review(item.id, agent);
        reviewed++;
        onReviewed();
      } catch (err) {
        if (!cancelled.current) failed.push(`${item.name}: ${errorText(err)}`);
      }
    }
    setProgress(null);
    const text = `${count(reviewed, "skill revisada", "skills revisadas")}${cancelled.current ? "; el resto se canceló" : ""}. La decisión sigue siendo tuya.`;
    onDone(failed.length > 0 ? { tone: "danger", text: `${text} Sin revisar: ${failed.join("; ")}` } : { tone: cancelled.current ? "warning" : "success", text });
  }

  return (
    <div className="row-actions">
      {progress ? (
        <>
          <span role="status">
            Revisando {progress.at} de {progress.total}: {progress.name}…
          </span>
          <button
            type="button"
            onClick={() => {
              cancelled.current = true;
              void api.cancelAgent();
            }}
          >
            Cancelar
          </button>
        </>
      ) : (
        <>
          <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
          <button type="button" disabled={!agent || disabled} onClick={() => void reviewAll()}>
            Revisar {chosen.length} con agente
          </button>
          {agent && (
            <span className="hint">
              Hará {count(chosen.length, "llamada", "llamadas")} a {providerName[agent]} con tu cuenta.
            </span>
          )}
        </>
      )}
    </div>
  );
}

/** Revisa o aprueba varias skills a la vez; la aprobación comparte motivo. */
function ApproveSelected({
  chosen,
  reviewer,
  agents,
  onReviewed,
  total,
  onSelectAll,
  onFeedback,
  onDone,
}: {
  chosen: QuarantineItem[];
  reviewer: ReviewerChoice;
  agents: Provider[];
  onReviewed: () => void;
  total: number;
  onSelectAll: (all: boolean) => void;
  onFeedback: (result: Feedback) => void;
  onDone: (result: Feedback) => void;
}) {
  const [reason, setReason] = useState("");
  const [running, setRunning] = useState(false);

  async function approveAll() {
    setRunning(true);
    const failed: string[] = [];
    // Una por una: un fallo no impide las demás y se informa de todos.
    for (const item of chosen) {
      try {
        await api.approve(item.id, false, reason.trim() || null);
      } catch (err) {
        failed.push(`${item.name}: ${errorText(err)}`);
      }
    }
    setRunning(false);
    setReason("");
    const approved = count(chosen.length - failed.length, "skill aprobada", "skills aprobadas");
    onDone(
      failed.length > 0
        ? { tone: "danger", text: `${approved}. Sin aprobar: ${failed.join("; ")}` }
        : { tone: "success", text: `${approved}. Ya se pueden usar desde la biblioteca.` },
    );
  }

  return (
    <div className="review">
      <label className="check">
        <input type="checkbox" checked={chosen.length === total} onChange={(e) => onSelectAll(e.target.checked)} />
        Seleccionar todas ({chosen.length} de {total})
      </label>
      {chosen.length > 0 && (
        <>
          <ReviewSelected chosen={chosen} reviewer={reviewer} agents={agents} disabled={running} onReviewed={onReviewed} onDone={onFeedback} />
          <TextField
            label="Motivo (opcional)"
            placeholder="Por ejemplo: auditadas, ver AUDITORIA.md"
            hint="Se guarda con la decisión. Reins no volverá a preguntar por estos hallazgos mientras sus archivos no cambien."
            value={reason}
            onChange={setReason}
          />
          <div className="row-actions">
            <button type="button" className="primary" disabled={running} onClick={approveAll}>
              {running ? "Aprobando…" : `Aprobar ${count(chosen.length, "skill", "skills")}`}
            </button>
          </div>
        </>
      )}
    </div>
  );
}

function QuarantineRow({
  item,
  agents,
  reviewer,
  focused,
  selected,
  onSelect,
  onChanged,
  onFeedback,
}: {
  item: QuarantineItem;
  agents: Provider[];
  reviewer: ReviewerChoice;
  /** Se abrió la Biblioteca para revisar esta. */
  focused: boolean;
  /** `null` si no hay selección múltiple. */
  selected: boolean | null;
  onSelect: (on: boolean) => void;
  onChanged: () => void;
  onFeedback: (f: Feedback) => void;
}) {
  const [agent, setAgent] = useState<Provider | null>(reviewer.agent);
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (focused) row.current?.scrollIntoView({ block: "nearest" });
  }, [focused]);
  const [goal, setGoal] = useState("");
  const [running, setRunning] = useState<"review" | "clean" | null>(null);
  const [error, setError] = useState<string | null>(null);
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
  const groups = groupFindings(item.findings);
  const important = groups.filter((g) => g.severity !== "info" && !g.accepted);
  const blocking = important.some((g) => g.severity === "block");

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
    <li ref={row} className="row">
      <Badge tone={blocking ? "danger" : "warning"}>{blocking ? "bloqueada" : "a revisar"}</Badge>
      <div className="row-body">
        <div className="row-title">
          {selected === null ? (
            item.name
          ) : (
            <label className="check">
              <input type="checkbox" checked={selected} onChange={(e) => onSelect(e.target.checked)} />
              {item.name}
            </label>
          )}
          {item.modified && <span className="muted"> · modificada</span>}
        </div>
        <p>{item.description}</p>
        <p className="meta">{tildePath(item.source)}</p>
        <p className="meta">{provenanceText(item)}</p>
        {item.replaces && <p className="hint">Al aprobarla sustituye a la versión instalada, si la hay.</p>}
        {root && <FileBrowser root={root} title={item.name} onClose={() => setRoot(null)} />}

        <details open={important.length <= 6}>
          <summary>
            {count(important.length, "hallazgo requiere", "hallazgos requieren")} decisión
            {groups.length > important.length ? ` (+${groups.length - important.length} informativos o ya aceptados)` : ""}
          </summary>
          <FindingGroups groups={groups} />
        </details>

        {item.review && <ReviewReport review={item.review} title="Opinión de" />}

        {item.cleanup ? (
          <div className="review">
            <p>
              <strong>Limpieza propuesta por {providerName[item.cleanup.agent]}:</strong> {item.cleanup.explanation}
            </p>
            <FileChanges changes={item.cleanup.changes} />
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
          <details className="more" open={running !== null || undefined}>
            <summary>Revisar o limpiar con un agente</summary>
            <div className="more-body">
              <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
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
          </details>
        )}

        {error && <Alert tone="danger">{error}</Alert>}

        <div className="row-actions decision">
          <button type="button" className="aside" aria-expanded={root !== null} onClick={toggleFiles}>
            {root ? "Ocultar archivos" : "Ver archivos"}
          </button>
          <ConfirmButton
            label="Rechazar"
            confirmLabel="Confirmar rechazo"
            detail="Se borra de la cuarentena."
            onConfirm={() => decide(() => api.reject(item.id), `«${item.name}» rechazada y borrada.`)}
          />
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
