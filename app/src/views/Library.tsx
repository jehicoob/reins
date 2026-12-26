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
import { tr } from "../i18n";

type LibraryTab = "quarantine" | "approved" | "import";
type SourceKind = ImportSource["kind"];
type Feedback = { tone: "success" | "warning" | "danger"; text: string } | null;

const actionLabel: Record<ImportAction, string> = { installed: tr("se instala", "is installed"), quarantined: tr("cuarentena", "quarantine"), skipped: tr("se omite", "is skipped") };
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

  if (error) return <Alert tone="danger">{tr("No se pudo leer la biblioteca: ", "Could not read the library: ")}{error}</Alert>;
  if (!index || !tab || !reviewer) return <Busy label={tr("Leyendo biblioteca…", "Reading library…")} />;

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
        label={tr("Biblioteca", "Library")}
        tabs={[
          { id: "quarantine", label: tr(`Cuarentena · ${quarantine.length}`, `Quarantine · ${quarantine.length}`) },
          { id: "approved", label: tr(`Aprobadas · ${skills.length}`, `Approved · ${skills.length}`) },
          { id: "import", label: tr("Importar", "Import") },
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
              setFeedback({ tone: "warning", text: tr(`${count(held, "skill importada espera", "skills importadas esperan")} tu decisión.`, `${count(held, "imported skill is", "imported skills are")} waiting for your decision.`) });
            }
            changed();
          }}
        />
      </div>

      <div role="tabpanel" id="lib-quarantine" aria-labelledby="lib-tab-quarantine" hidden={tab !== "quarantine"}>
        {quarantine.length === 0 ? (
          <Empty>{tr("No hay nada pendiente de revisión.", "Nothing is waiting for review.")}</Empty>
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
              {checking ? tr("Consultando GitHub…", "Checking GitHub…") : tr("Buscar versiones nuevas", "Look for new versions")}
            </button>
          </div>
        )}
        {updates && <UpdatesSummary updates={updates} />}
        {skills.length === 0 ? (
          <Empty>{tr("La biblioteca está vacía. Importa una skill desde una carpeta, un .zip o una URL.", "The library is empty. Import a skill from a folder, a .zip or a URL.")}</Empty>
        ) : (
          <ul className="rows">
            {skills.map((s) => (
              <li key={`${s.scope}/${s.name}`} className="row">
                {s.scope === "corporate" ? <Badge tone="accent">{tr("corporativa", "corporate")}</Badge> : <Badge>personal</Badge>}
                <div className="row-body">
                  <div className="row-title">
                    {s.name}
                    {s.modified && <span className="muted">{tr(" · modificada", " · modified")}</span>}
                  </div>
                  <p>{s.description}</p>
                  <p className="meta">{tildePath(s.source)}</p>
                  <p className="meta">{provenanceText(s)}</p>
                  {index.approvals?.[`${s.scope}/${s.name}`]?.reason && (
                    <p className="meta">{tr("Aprobada: ", "Approved: ")}{index.approvals[`${s.scope}/${s.name}`].reason}</p>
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
                      {browsing === `${s.scope}/${s.name}` ? tr("Ocultar archivos", "Hide files") : tr("Ver archivos", "View files")}
                    </button>
                    {s.scope === "personal" && (
                      <ConfirmButton
                        label={tr("Eliminar", "Delete")}
                        confirmLabel={tr("Eliminar skill", "Delete skill")}
                        detail={tr("Se borra de la biblioteca.", "It is deleted from the library.")}
                        onConfirm={async () => {
                          try {
                            await api.removeSkill(s.name);
                            setFeedback({ tone: "success", text: tr(`«${s.name}» eliminada de la biblioteca.`, `“${s.name}” deleted from the library.`) });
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
      <p>{outdated > 0 ? tr(`${count(outdated, "skill tiene", "skills tienen")} versión nueva.`, `${count(outdated, "skill has", "skills have")} a new version.`) : tr("No hay versiones nuevas.", "There are no new versions.")}</p>
      {unknown.map((u) => (
        <p key={`${u.scope}/${u.name}`}>
          {tr("«", "“")}{u.name}{tr("» no se pudo comprobar: ", "” could not be checked: ")}{u.detail}.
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
        {c.after === null ? tr("Eliminar", "Delete") : c.before === null ? tr("Crear", "Create") : tr("Modificar", "Modified")} <code>{c.path}</code>
      </p>
      {c.diff.length > 0 ? <DiffView lines={c.diff} /> : <p className="hint">{tr("Vacío o demasiado grande para mostrar la diferencia.", "Empty or too large to show the difference.")}</p>}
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
        onDone(tr(`La versión nueva de «${skill.name}» está en cuarentena; la instalada sigue en uso.`, `The new version of “${skill.name}” is in quarantine; the installed one is still in use.`));
      else onDone(tr(`«${skill.name}» actualizada.`, `“${skill.name}” updated.`));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="review">
      <p>
        <Badge tone="accent">{tr("versión nueva", "new version")}</Badge>
        {report && tr(` ${count(report.changes.length, "archivo cambia", "archivos cambian")}`, ` ${count(report.changes.length, "file changes", "files change")}`)}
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
            <p className="hint">{tr("Tiene hallazgos nuevos: quedará en cuarentena y la instalada seguirá en uso hasta que la apruebes.", "It has new findings: it will go to quarantine and the installed one will stay in use until you approve it.")}</p>
          )}
          {report.local_changes && (
            <Alert tone="warning">{tr("Tu copia tiene cambios propios. Al actualizar se pierden: arriba aparecen como líneas eliminadas.", "Your copy has changes of its own. Updating loses them: they appear above as removed lines.")}</Alert>
          )}
        </>
      )}
      {summary && <ReviewReport review={summary} title={tr("Resumen de", "Summary by")} />}
      {report?.to && (
        <div className="row-actions">
          <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
          <button type="button" disabled={!agent || explaining || running} onClick={() => void explain()}>
            {explaining ? tr("Resumiendo…", "Summarizing…") : tr("Resumir cambios con agente", "Summarize changes with an agent")}
          </button>
          {explaining && (
            <button type="button" onClick={() => api.cancelAgent()}>
              {tr("Cancelar", "Cancel")}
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
            {running ? tr("Actualizando…", "Updating…") : report.local_changes ? tr("Actualizar y perder mis cambios", "Update and lose my changes") : tr("Actualizar", "Update")}
          </button>
        ) : (
          <button type="button" disabled={running} onClick={() => run("preview")}>
            {running ? tr("Descargando…", "Downloading…") : tr("Ver cambios", "View changes")}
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
      filters: kind === "zip" ? [{ name: tr("Archivo ZIP", "ZIP file"), extensions: ["zip"] }] : undefined,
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
    <Section title={tr("Importar skills o plugins", "Import skills or plugins")}>
      <p className="lead">
        {tr("Todo lo que importes pasa por las reglas de seguridad y, si lo activas en «Ajustes», por la revisión de un agente. Lo dudoso queda en cuarentena hasta que decidas.", "Everything you import goes through the security rules and, if you turn it on in “Settings”, through an agent's review. Anything doubtful stays in quarantine until you decide.")}
      </p>
      <div className="segmented" role="radiogroup" aria-label={tr("Origen", "Source")}>
        {(
          [
            ["url", tr("URL o GitHub", "URL or GitHub")],
            ["folder", tr("Carpeta", "Folder")],
            ["zip", tr("Archivo .zip", ".zip file")],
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
          label={tr("Dirección", "Address")}
          placeholder={tr("https://github.com/organizacion/repositorio/tree/main/skills/nombre", "https://github.com/organization/repository/tree/main/skills/name")}
          hint={tr("Un repositorio o carpeta de GitHub, un .zip o un SKILL.md accesible por https.", "A GitHub repository or folder, a .zip or a SKILL.md reachable over https.")}
          value={location}
          onChange={setLocation}
        />
      ) : (
        <div className="inline-form">
          <TextField label={kind === "folder" ? tr("Carpeta", "Folder") : tr("Archivo", "File")} mono value={location} onChange={setLocation} />
          <button type="button" onClick={pick}>
            {tr("Elegir…", "Choose…")}
          </button>
        </div>
      )}
      <label className="field">
        <span>{tr("Añadir al perfil", "Add to profile")}</span>
        <select value={attach} disabled={corporate} onChange={(e) => setAttach(e.target.value)}>
          <option value="">{tr("No añadir (solo biblioteca)", "Do not add (library only)")}</option>
          {profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      <details className="more">
        <summary>{tr("Más opciones", "More options")}{changedOptions > 0 && tr(` (${changedOptions} en uso)`, ` (${changedOptions} in use)`)}</summary>
        <div className="more-body">
          <TextField label={tr("Nombre nuevo (opcional)", "New name (optional)")} value={rename} onChange={setRename} hint={tr("Solo si importas una única skill.", "Only if you import a single skill.")} />
          <label className="check">
            <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} />
            {tr("Reemplazar si ya existe una skill con el mismo nombre", "Replace if a skill with the same name already exists")}
          </label>
          <label className="check">
            <input type="checkbox" checked={skillsOnly} onChange={(e) => setSkillsOnly(e.target.checked)} />
            {tr("Solo skills: no añadir los subagentes ni los MCP de los plugins", "Skills only: do not add the plugins' subagents or MCP servers")}
          </label>
          <label className="check">
            <input type="checkbox" checked={corporate} onChange={(e) => setCorporate(e.target.checked)} />
            {tr("Importar para la política corporativa (biblioteca corporativa)", "Import for the corporate policy (corporate library)")}
          </label>
        </div>
      </details>
      <div className="row-actions">
        <button type="button" onClick={() => run(true)} disabled={running || !location.trim() || preview !== null}>
          {tr("Ver qué trae", "See what it contains")}
        </button>
        <button type="button" className="primary" onClick={() => run(false)} disabled={running || !location.trim() || nothing}>
          {preview && preview.items.length > 0 ? tr(`Importar ${count(included.length, "skill", "skills")}`, `Import ${count(included.length, "skill", "skills")}`) : tr("Importar", "Import")}
        </button>
      </div>
      {running && <Busy label={tr("Descargando y analizando…", "Downloading and scanning…")} />}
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
        <strong>{tr("Vista previa.", "Preview.")}</strong>{tr(" No se ha escrito nada. Desmarca lo que no quieras traer.", " Nothing has been written. Uncheck what you do not want to bring in.")}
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
                {[item.license ? tr(`Licencia ${item.license}`, `License ${item.license}`) : tr("Sin licencia conocida", "No known license"), item.plugin && `plugin ${item.plugin}`, item.path]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
              {item.reason && <p>{item.reason}</p>}
              {item.findings.length > 0 && (
                <details>
                  <summary>{count(item.findings.length, tr("hallazgo", "finding"), tr("hallazgos", "findings"))}</summary>
                  <FindingGroups groups={item.findings} />
                </details>
              )}
            </div>
          </li>
        ))}
      </ul>
      {preview.agents_added.length > 0 && <p>{tr("Subagentes que se añadirían: ", "Subagents that would be added: ")}{preview.agents_added.join(", ")}.</p>}
      {preview.mcp_added.length > 0 && <p>{tr("Servidores MCP que se añadirían: ", "MCP servers that would be added: ")}{preview.mcp_added.join(", ")}.</p>}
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
        {tr("La política fija ", "The policy sets ")}{providerName[reviewer.missing]}{tr(" como revisor y no está instalado. Reins no lo cambia por otro: instálalo o revísala a mano.", " as reviewer and it is not installed. Reins does not swap it for another: install it or review it yourself.")}
      </p>
    );
  if (reviewer.locked && reviewer.agent) return <p className="hint">{tr("Revisa ", "Reviewed by ")}{providerName[reviewer.agent]}{tr(": lo fija la política.", ": set by the policy.")}</p>;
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
        {review.recommendation === "approve" ? tr("aprobar", "approve") : review.recommendation === "reject" ? tr("rechazar", "reject") : tr("revisar", "review")}
        {review.telemetry && tr(" · detecta telemetría", " · detects telemetry")}
        {review.network && tr(" · hace llamadas de red", " · makes network calls")}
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
      <p className="hint">{tr("La opinión del agente es orientativa: el contenido revisado podría intentar engañarlo.", "The agent's opinion is guidance only: the reviewed content could try to deceive it.")}</p>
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
    const text = tr(`${count(reviewed, "skill revisada", "skills revisadas")}${cancelled.current ? "; el resto se canceló" : ""}. La decisión sigue siendo tuya.`, `${count(reviewed, "skill reviewed", "skills reviewed")}${cancelled.current ? "; the rest was cancelled" : ""}. The decision is still yours.`);
    onDone(failed.length > 0 ? { tone: "danger", text: tr(`${text} Sin revisar: ${failed.join("; ")}`, `${text} Not reviewed: ${failed.join("; ")}`) } : { tone: cancelled.current ? "warning" : "success", text });
  }

  return (
    <div className="row-actions">
      {progress ? (
        <>
          <span role="status">
            {tr("Revisando ", "Reviewing ")}{progress.at}{tr(" de ", " of ")}{progress.total}: {progress.name}…
          </span>
          <button
            type="button"
            onClick={() => {
              cancelled.current = true;
              void api.cancelAgent();
            }}
          >
            {tr("Cancelar", "Cancel")}
          </button>
        </>
      ) : (
        <>
          <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
          <button type="button" disabled={!agent || disabled} onClick={() => void reviewAll()}>
            {tr("Revisar ", "Review ")}{chosen.length}{tr(" con agente", " with an agent")}
          </button>
          {agent && (
            <span className="hint">
              {tr("Hará ", "It will make ")}{count(chosen.length, tr("llamada", "call"), tr("llamadas", "calls"))} {tr("a", "to")} {providerName[agent]}{tr(" con tu cuenta.", " with your account.")}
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
    const approved = count(chosen.length - failed.length, tr("skill aprobada", "skill approved"), tr("skills aprobadas", "skills approved"));
    onDone(
      failed.length > 0
        ? { tone: "danger", text: tr(`${approved}. Sin aprobar: ${failed.join("; ")}`, `${approved}. Not approved: ${failed.join("; ")}`) }
        : { tone: "success", text: tr(`${approved}. Ya se pueden usar desde la biblioteca.`, `${approved}. They can now be used from the library.`) },
    );
  }

  return (
    <div className="review">
      <label className="check">
        <input type="checkbox" checked={chosen.length === total} onChange={(e) => onSelectAll(e.target.checked)} />
        {tr("Seleccionar todas (", "Select all (")}{chosen.length}{tr(" de ", " of ")}{total})
      </label>
      {chosen.length > 0 && (
        <>
          <ReviewSelected chosen={chosen} reviewer={reviewer} agents={agents} disabled={running} onReviewed={onReviewed} onDone={onFeedback} />
          <TextField
            label={tr("Motivo (opcional)", "Reason (optional)")}
            placeholder={tr("Por ejemplo: auditadas, ver AUDITORIA.md", "For example: audited, see AUDIT.md")}
            hint={tr("Se guarda con la decisión. Reins no volverá a preguntar por estos hallazgos mientras sus archivos no cambien.", "It is saved with the decision. Reins will not ask about these findings again while the files stay the same.")}
            value={reason}
            onChange={setReason}
          />
          <div className="row-actions">
            <button type="button" className="primary" disabled={running} onClick={approveAll}>
              {running ? tr("Aprobando…", "Approving…") : tr(`Aprobar ${count(chosen.length, "skill", "skills")}`, `Approve ${count(chosen.length, "skill", "skills")}`)}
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
      <Badge tone={blocking ? "danger" : "warning"}>{blocking ? tr("bloqueada", "blocked") : tr("a revisar", "to review")}</Badge>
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
          {item.modified && <span className="muted">{tr(" · modificada", " · modified")}</span>}
        </div>
        <p>{item.description}</p>
        <p className="meta">{tildePath(item.source)}</p>
        <p className="meta">{provenanceText(item)}</p>
        {item.replaces && <p className="hint">{tr("Al aprobarla sustituye a la versión instalada, si la hay.", "Approving it replaces the installed version, if there is one.")}</p>}
        {root && <FileBrowser root={root} title={item.name} onClose={() => setRoot(null)} />}

        <details open={important.length <= 6}>
          <summary>
            {count(important.length, tr("hallazgo requiere", "finding needs"), tr("hallazgos requieren", "findings need"))}{tr(" decisión", " decision")}
            {groups.length > important.length ? tr(` (+${groups.length - important.length} informativos o ya aceptados)`, ` (+${groups.length - important.length} informational or already accepted)`) : ""}
          </summary>
          <FindingGroups groups={groups} />
        </details>

        {item.review && <ReviewReport review={item.review} title={tr("Opinión de", "Opinion from")} />}

        {item.cleanup ? (
          <div className="review">
            <p>
              <strong>{tr("Limpieza propuesta por ", "Cleanup proposed by ")}{providerName[item.cleanup.agent]}:</strong> {item.cleanup.explanation}
            </p>
            <FileChanges changes={item.cleanup.changes} />
            <div className="row-actions">
              <button type="button" onClick={() => decide(() => api.discardCleanup(item.id), tr("Propuesta descartada.", "Proposal discarded."))}>
                {tr("Descartar propuesta", "Discard proposal")}
              </button>
              <button
                type="button"
                className="primary"
                onClick={() =>
                  decide(() => api.acceptCleanup(item.id), tr("Limpieza aplicada y analizada de nuevo. Revisa el resultado y apruébala si es correcto.", "Cleanup applied and scanned again. Review the result and approve it if it is right."))
                }
              >
                {tr("Aplicar limpieza", "Apply cleanup")}
              </button>
            </div>
          </div>
        ) : (
          <details className="more" open={running !== null || undefined}>
            <summary>{tr("Revisar o limpiar con un agente", "Review or clean up with an agent")}</summary>
            <div className="more-body">
              <ReviewerPicker value={agent} onChange={setAgent} agents={agents} reviewer={reviewer} />
              <TextField
                label={tr("Qué limpiar (opcional)", "What to clean up (optional)")}
                placeholder={tr("Por defecto: quitar telemetría, red innecesaria y comportamientos peligrosos", "By default: remove telemetry, unnecessary network calls and dangerous behavior")}
                value={goal}
                onChange={setGoal}
              />
              <div className="row-actions">
                <button type="button" disabled={!agent || running !== null} onClick={() => act("review")}>
                  {running === "review" ? tr("Revisando…", "Reviewing…") : tr("Revisar con agente", "Review with an agent")}
                </button>
                <button type="button" disabled={!agent || running !== null} onClick={() => act("clean")}>
                  {running === "clean" ? tr("Preparando propuesta…", "Preparing proposal…") : tr("Limpiar con agente", "Clean up with an agent")}
                </button>
                {running && (
                  <button type="button" onClick={() => api.cancelAgent()}>
                    {tr("Cancelar", "Cancel")}
                  </button>
                )}
              </div>
            </div>
          </details>
        )}

        {error && <Alert tone="danger">{error}</Alert>}

        <div className="row-actions decision">
          <button type="button" className="aside" aria-expanded={root !== null} onClick={toggleFiles}>
            {root ? tr("Ocultar archivos", "Hide files") : tr("Ver archivos", "View files")}
          </button>
          <ConfirmButton
            label={tr("Rechazar", "Reject")}
            confirmLabel={tr("Confirmar rechazo", "Confirm rejection")}
            detail={tr("Se borra de la cuarentena.", "It is deleted from quarantine.")}
            onConfirm={() => decide(() => api.reject(item.id), tr(`«${item.name}» rechazada y borrada.`, `“${item.name}” rejected and deleted.`))}
          />
          <button
            type="button"
            className="primary"
            onClick={() =>
              decide(
                () => api.approve(item.id, false),
                tr(`«${item.name}» aprobada e instalada en la biblioteca${item.attach_to ? " y añadida al perfil" : ""}.`, `“${item.name}” approved and installed in the library${item.attach_to ? " and added to the profile" : ""}.`),
              )
            }
          >
            {tr("Aprobar e instalar", "Approve and install")}
          </button>
        </div>
      </div>
    </li>
  );
}
