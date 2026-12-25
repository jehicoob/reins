// Ajustes del perfil (antes «Editor»): datos del perfil, listas de sus piezas, variables y vista
// TOML avanzada. Las piezas no se editan aquí: cada fila abre su vista de pieza
// (docs/spec/20-vista-pieza.md), la única fuente de edición de una pieza. Toda escritura pasa
// por el núcleo, que valida con las mismas reglas que el CLI.

import { useCallback, useEffect, useRef, useState } from "react";
import { open as openDialog } from "../dialogs";
import { api, errorText, providerName } from "../api";
import { ProviderChecks, shortPath } from "../pickers";
import { Alert, Badge, Busy, Empty, Section, Tabs, TextField } from "../components";
import { POLICY_ID } from "../types";
import { FileBrowser } from "./LazyFileBrowser";
import type { EnvVar, LibraryIndex, Layer, Meta, InstructionsPreview, Privacy, ProfileDetail, ProfileSummary, Provider } from "../types";

export type EditorTab = "general" | "instructions" | "agents" | "mcp" | "skills" | "hooks" | "env" | "advanced";
type Tab = EditorTab;
type Feedback = { tone: "success" | "danger"; text: string } | null;

const ENV = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** Completa los campos que el núcleo omite cuando están vacíos. */
function normalize(layer: Layer): Layer {
  return {
    ...layer,
    orchestrator: layer.orchestrator ?? {},
    delegation: layer.delegation ?? {},
    agents: (layer.agents ?? []).map((a) => ({
      ...a,
      instructions: a.instructions ?? "",
      providers: a.providers ?? [],
      models: a.models ?? {},
    })),
    mcp: (layer.mcp ?? []).map((m) => ({
      ...m,
      args: m.args ?? [],
      env_vars: m.env_vars ?? [],
      header_env: m.header_env ?? {},
      env: m.env ?? {},
      providers: m.providers ?? [],
    })),
    skills: layer.skills ?? [],
    hooks: (layer.hooks ?? []).map((h) => ({ ...h, providers: h.providers ?? [] })),
    env: layer.env ?? [],
  };
}

/** Convierte "" en null para los campos opcionales. */
const orNull = (value: string) => (value.trim() === "" ? null : value);

/** Propuesta del asistente que se aplica al borrador sin guardarla. */
export interface IncomingDraft {
  id: string;
  layer: Layer;
  token: number;
}

export function Editor({
  initialId,
  initialTab = "general",
  incoming,
  externalRevision,
  onContext,
  onChanged,
  onImportSkill,
  onOpenPiece,
  onAddPiece,
}: {
  initialId: string | null;
  initialTab?: EditorTab;
  incoming: IncomingDraft | null;
  /** Cambia cuando el asistente guarda un perfil desde fuera del editor. */
  externalRevision: number;
  /** Informa del perfil abierto, para que el asistente pueda aplicar al borrador. */
  onContext: (id: string | null) => void;
  onChanged: () => void;
  onImportSkill: (profileId: string) => void;
  /** Abre la vista de una pieza (`node` del lienzo) y cierra la hoja (D8). `tab` es la pestaña
   * a la que vuelve «← Ajustes del perfil». */
  onOpenPiece: (node: string, tab: EditorTab) => void;
  /** Abre el catálogo de piezas para añadir una. */
  onAddPiece: () => void;
}) {
  const [profiles, setProfiles] = useState<ProfileSummary[] | null>(null);
  const [id, setId] = useState<string | null>(initialId);
  const [detail, setDetail] = useState<ProfileDetail | null>(null);
  const [draft, setDraft] = useState<Layer | null>(null);
  const [dirty, setDirty] = useState(false);
  const [tab, setTab] = useState<Tab>(initialTab);
  const [externalChange, setExternalChange] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pendingSwitch, setPendingSwitch] = useState<string | null>(null);
  // Fila pulsada con cambios sin guardar en la hoja: espera a «Guardar», «Descartar» o «Seguir aquí».
  const [pendingOpen, setPendingOpen] = useState<string | null>(null);

  const [policyName, setPolicyName] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([api.listProfiles(), api.getPolicy()])
      .then(([list, policy]) => {
        setProfiles(list);
        setPolicyName(policy.layer ? policy.layer.meta?.name ?? "Política corporativa" : null);
        setId((current) => current ?? list.find((p) => p.active)?.id ?? list[0]?.id ?? (policy.layer ? POLICY_ID : null));
      })
      .catch((err) => setError(errorText(err)));
  }, []);

  const load = useCallback((profileId: string) => {
    api
      .getProfile(profileId)
      .then((d) => {
        setDetail(d);
        setDraft(normalize(d.layer));
        setDirty(false);
        setError(null);
      })
      .catch((err) => setError(errorText(err)));
  }, []);

  useEffect(() => {
    if (id) load(id);
  }, [id, load]);

  useEffect(() => {
    onContext(id);
    return () => onContext(null);
  }, [id, onContext]);

  // Propuesta del asistente: entra en el borrador y queda pendiente de guardar.
  useEffect(() => {
    if (!incoming || incoming.id !== id) return;
    setDraft(normalize(incoming.layer));
    setDirty(true);
    setFeedback({ tone: "success", text: "Propuesta del asistente aplicada al borrador. Revísala y pulsa «Guardar perfil»." });
  }, [incoming, id]);

  // El asistente guardó desde fuera: recarga si no hay cambios propios; si los hay, avisa.
  const firstRevision = useRef(externalRevision);
  useEffect(() => {
    if (externalRevision === firstRevision.current || !id) return;
    firstRevision.current = externalRevision;
    if (dirty) setExternalChange(true);
    else load(id);
    // Solo reacciona al cambio de revisión.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [externalRevision]);

  function update(change: (layer: Layer) => Layer) {
    setDraft((current) => (current ? change(current) : current));
    setDirty(true);
    setFeedback(null);
  }

  async function save(): Promise<boolean> {
    if (!id || !draft) return false;
    setSaving(true);
    setFeedback(null);
    try {
      await api.saveProfile(id, draft);
      setFeedback({ tone: "success", text: "Perfil guardado. Revisa «Cambios» para aplicarlo." });
      load(id);
      onChanged();
      return true;
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
      return false;
    } finally {
      setSaving(false);
    }
  }

  /** Pulsar una pieza: abre su vista; con cambios en la hoja, antes se elige qué hacer. */
  const open = (node: string) => {
    if (dirty) setPendingOpen(node);
    else onOpenPiece(node, tab);
  };

  if (error) return <Alert tone="danger">No se pudo abrir el perfil: {error}</Alert>;
  if (!profiles) return <Busy label="Leyendo perfiles…" />;
  if (profiles.length === 0 && !policyName) {
    return (
      <Section title="Editor">
        <Empty>No hay perfiles. Crea uno en «Perfiles».</Empty>
      </Section>
    );
  }
  if (!detail || !draft || !id) return <Busy label="Abriendo perfil…" />;

  const structured = tab !== "advanced";
  const isPolicy = id === POLICY_ID;
  const wide = tab === "advanced";

  return (
    <div className={wide ? "page" : "page form"}>
      <header className="page-head">
        <div>
          <span className="crumbs">{isPolicy ? "Perfiles / Política corporativa" : "Perfiles"}</span>
          <h1>{draft.meta?.name || id}</h1>
          <p className="subtitle">
            {isPolicy
              ? "Política corporativa: prevalece sobre cualquier perfil. Expórtala desde «Perfiles» para repartirla."
              : profiles.find((p) => p.id === id)?.active
                ? `Perfil activo${policyName ? ` · se combina con la política «${policyName}»` : ""}`
                : "Perfil inactivo: actívalo en la barra superior para aplicarlo"}
          </p>
        </div>
        <div className="page-head-actions">
          <label className="field inline">
            <span>Editar</span>
            <select
              value={pendingSwitch ?? id}
              onChange={(e) => {
                if (dirty) setPendingSwitch(e.target.value);
                else setId(e.target.value);
              }}
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                  {p.active ? " (activo)" : ""}
                </option>
              ))}
              {policyName && <option value={POLICY_ID}>{policyName} (política)</option>}
            </select>
          </label>
          {structured && (
            <button type="button" className="primary" onClick={save} disabled={!dirty || saving} title={dirty ? undefined : "Sin cambios que guardar"}>
              {saving ? "Guardando…" : dirty ? "Guardar perfil" : "Guardado"}
            </button>
          )}
        </div>
      </header>
      <Tabs
        current={tab}
        onChange={setTab}
        idPrefix="ed"
        label="Secciones de los ajustes del perfil"
        tabs={[
          { id: "general", label: "General" },
          { id: "instructions", label: "Instrucciones" },
          { id: "agents", label: `Subagentes ${draft.agents?.length ?? 0}` },
          { id: "mcp", label: `MCP ${draft.mcp?.length ?? 0}` },
          { id: "skills", label: `Skills ${draft.skills?.length ?? 0}` },
          { id: "hooks", label: `Hooks ${draft.hooks?.length ?? 0}` },
          { id: "env", label: `Variables ${draft.env?.length ?? 0}` },
          { id: "advanced", label: "Avanzado" },
        ]}
      />
      {pendingSwitch && (
        <div className="confirm" role="group" aria-label="Cambios sin guardar">
          <p>Hay cambios sin guardar en este perfil. ¿Descartarlos y abrir el otro?</p>
          <div className="confirm-actions">
            <button type="button" onClick={() => setPendingSwitch(null)}>
              Seguir editando
            </button>
            <button
              type="button"
              className="danger"
              autoFocus
              onClick={() => {
                setId(pendingSwitch);
                setPendingSwitch(null);
              }}
            >
              Descartar y cambiar
            </button>
          </div>
        </div>
      )}
      {pendingOpen && (
        <div className="confirm" role="group" aria-label="Cambios sin guardar">
          <p>Hay cambios sin guardar en los ajustes del perfil.</p>
          <div className="confirm-actions">
            <button type="button" autoFocus onClick={() => setPendingOpen(null)}>
              Seguir aquí
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => {
                const node = pendingOpen;
                setPendingOpen(null);
                setDirty(false);
                onOpenPiece(node, tab);
              }}
            >
              Descartar
            </button>
            <button
              type="button"
              className="primary"
              onClick={async () => {
                const node = pendingOpen;
                if (await save()) {
                  setPendingOpen(null);
                  onOpenPiece(node, tab);
                }
              }}
            >
              Guardar
            </button>
          </div>
        </div>
      )}
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
      {externalChange && (
        <div className="confirm" role="group" aria-label="Perfil guardado desde el asistente">
          <p>El asistente guardó cambios en este perfil y aquí tienes cambios sin guardar.</p>
          <div className="confirm-actions">
            <button type="button" onClick={() => setExternalChange(false)}>
              Mantener mi borrador
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => {
                setExternalChange(false);
                load(id);
              }}
            >
              Recargar y descartar mi borrador
            </button>
          </div>
        </div>
      )}
      {dirty && structured && <p className="hint">Hay cambios sin guardar.</p>}

      <div role="tabpanel" id={`ed-${tab}`} aria-labelledby={`ed-tab-${tab}`}>
        {tab === "general" && <GeneralTab draft={draft} update={update} onOpen={open} />}
        {tab === "instructions" && <InstructionsTab id={id} draft={draft} update={update} onOpen={() => open("instructions")} />}
        {tab === "agents" && (
          <PieceList
            title="Subagentes"
            lead="Un subagente es un asistente especializado al que el agente principal delega una tarea concreta. Pulsa uno para ver y editar su archivo."
            empty="Sin subagentes. Añade uno desde el catálogo para que el orquestador pueda delegar tareas concretas."
            rows={(draft.agents ?? []).map((a) => ({ name: a.name, detail: clientsText(a.providers) }))}
            addLabel="Añadir desde el catálogo"
            onAdd={onAddPiece}
            onOpen={(name) => open(`agent:${name}`)}
            onRemove={(name) => update((l) => ({ ...l, agents: (l.agents ?? []).filter((a) => a.name !== name) }))}
          />
        )}
        {tab === "mcp" && (
          <PieceList
            title="Servidores MCP"
            lead="Las credenciales se indican por el nombre de una variable de entorno; Reins nunca guarda su valor. Pulsa uno para ver y editar su archivo."
            empty="Sin servidores MCP."
            rows={(draft.mcp ?? []).map((m) => ({ name: m.name, detail: `${m.type} · ${clientsText(m.providers)}` }))}
            addLabel="Añadir desde el catálogo"
            onAdd={onAddPiece}
            onOpen={(name) => open(`mcp:${name}`)}
            onRemove={(name) => update((l) => ({ ...l, mcp: (l.mcp ?? []).filter((m) => m.name !== name) }))}
          />
        )}
        {tab === "skills" && <SkillsTab draft={draft} update={update} onImport={() => onImportSkill(id)} onOpen={(name) => open(`skill:${name}`)} />}
        {tab === "hooks" && (
          <PieceList
            title="Hooks"
            lead="Comandos que el cliente ejecuta en un evento. Reins solo gestiona los suyos: los hooks de otras herramientas se conservan."
            empty="Sin hooks propios."
            rows={(draft.hooks ?? []).map((h) => ({ name: h.name, detail: `${h.event} · ${clientsText(h.providers)}` }))}
            addLabel="Añadir desde el catálogo"
            onAdd={onAddPiece}
            onOpen={(name) => open(`hook:${name}`)}
            onRemove={(name) => update((l) => ({ ...l, hooks: (l.hooks ?? []).filter((h) => h.name !== name) }))}
          />
        )}
        {tab === "env" && <EnvTab draft={draft} update={update} />}
        {tab === "advanced" && (
          <AdvancedTab
            detail={detail}
            onSaved={() => {
              load(id);
              onChanged();
            }}
          />
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- General

/** Datos descriptivos actuales, o unos vacíos si el perfil aún no tiene `[meta]`. */
function emptyMeta(meta: Meta | null | undefined): Meta {
  return { name: meta?.name ?? "", description: meta?.description ?? null, version: meta?.version ?? null };
}

function GeneralTab({ draft, update, onOpen }: { draft: Layer; update: (f: (l: Layer) => Layer) => void; onOpen: (node: string) => void }) {
  return (
    <>
      <Section title="Datos del perfil">
        <div className="stack-fields">
          <TextField
            label="Nombre"
            value={draft.meta?.name ?? ""}
            onChange={(name) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), name } }))}
          />
          <TextField
            label="Descripción"
            value={draft.meta?.description ?? ""}
            onChange={(description) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), description: orNull(description) } }))}
          />
          <TextField
            label="Versión"
            value={draft.meta?.version ?? ""}
            placeholder="1.0.0"
            hint="MAYOR.MENOR.PARCHE. Súbela al publicar cambios: Reins avisa si alguien importa una versión anterior."
            onChange={(version) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), version: orNull(version) } }))}
          />
        </div>
      </Section>

      <Section title="Clientes de destino">
        <ProviderChecks legend="Este perfil se instala en" value={draft.providers ?? []} onChange={(providers) => update((l) => ({ ...l, providers: providers.length ? providers : null }))} />
      </Section>

      <PrivacySection draft={draft} update={update} />

      <Section title="Agente principal">
        <p className="lead">Su modelo, su esfuerzo y la delegación se ajustan en su propia vista.</p>
        <ul className="lz-list">
          <li>
            <button type="button" onClick={() => onOpen("main")}>
              <span>Agente principal</span>
              <span className="r">Abrir su vista</span>
            </button>
          </li>
        </ul>
      </Section>
    </>
  );
}

const PRIVACY: { field: keyof Privacy; label: string; hint: string }[] = [
  {
    field: "disable_telemetry",
    label: "No enviar métricas de uso",
    hint: "Claude Code y Codex. En Claude Code también deja de recibir funciones en pruebas.",
  },
  {
    field: "disable_reports",
    label: "No enviar errores ni comentarios",
    hint: "Claude Code deja de enviar errores; Codex, el comando de comentarios.",
  },
  {
    field: "disable_nonessential_traffic",
    label: "Cortar todo el tráfico no esencial de Claude Code",
    hint: "También apaga sus actualizaciones automáticas y el control remoto: tendrás que actualizarlo tú. Codex no tiene equivalente.",
  },
];

/** Qué envían los clientes a sus fabricantes. Desmarcar equivale a no decir nada. */
function PrivacySection({ draft, update }: { draft: Layer; update: (f: (l: Layer) => Layer) => void }) {
  return (
    <Section title="Privacidad de los clientes">
      <p className="lead">
        Reins no envía nada. Esto ajusta lo que Claude Code y Codex mandan a sus fabricantes. Si la política corporativa ya apaga
        algo, sigue apagado aunque aquí no lo marques.
      </p>
      {PRIVACY.map(({ field, label, hint }) => (
        <label key={field} className="check">
          <input
            type="checkbox"
            checked={draft.privacy?.[field] === true}
            onChange={(e) => {
              const on = e.target.checked;
              update((l) => ({ ...l, privacy: { ...l.privacy, [field]: on ? true : null } }));
            }}
          />
          <span>
            {label}
            <small className="field-hint">{hint}</small>
          </span>
        </label>
      ))}
    </Section>
  );
}

// ---------------------------------------------------------------- Instrucciones

const ORIGIN_TEXT: Record<string, string> = { corporate: "Política corporativa", personal: "Perfil personal" };

function InstructionsTab({ id, draft, update, onOpen }: { id: string; draft: Layer; update: (f: (l: Layer) => Layer) => void; onOpen: () => void }) {
  const [preview, setPreview] = useState<InstructionsPreview[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const draftText = JSON.stringify(draft);

  useEffect(() => {
    const timer = setTimeout(() => {
      api
        .instructionsPreview(id, JSON.parse(draftText) as Layer)
        .then((p) => {
          setPreview(p);
          setError(null);
        })
        .catch((err) => setError(errorText(err)));
    }, 300);
    return () => clearTimeout(timer);
  }, [id, draftText]);

  async function chooseFile() {
    const file = await openDialog({ multiple: false, filters: [{ name: "Markdown", extensions: ["md", "markdown", "txt"] }] });
    if (typeof file === "string") update((l) => ({ ...l, instructions_file: file }));
  }

  const parts = preview?.[0]?.parts ?? [];
  const files = parts.filter((p) => p.kind === "file");

  return (
    <>
      <Section title="Cómo se forman las instrucciones">
        <p className="lead">
          Cada cliente lee unas instrucciones al empezar (<code>CLAUDE.md</code> en Claude Code y <code>AGENTS.md</code> en Codex). Reins
          las arma juntando la política corporativa y este perfil, siempre en este orden: primero lo corporativo y después lo tuyo. Nada
          se descarta.
        </p>
        {error && <Alert tone="danger">{error}</Alert>}
        {!preview && !error && <Busy label="Calculando…" />}
        {preview && parts.length === 0 && <Empty>Todavía no hay instrucciones ni en la política ni en este perfil.</Empty>}
        {parts.length > 0 && (
          <ol className="composition">
            {parts.map((part, i) => (
              <li key={`${part.origin}-${part.kind}-${i}`} className="composition-part">
                <span className="step">{i + 1}</span>
                <span>
                  <strong>{ORIGIN_TEXT[part.origin]}</strong> · {part.kind === "file" ? "archivo base" : "texto escrito aquí"}
                  {part.path && (
                    <>
                      {" "}
                      <code>{shortPath(part.path)}</code>
                    </>
                  )}
                  {part.missing && <Badge tone="danger">no existe</Badge>}
                </span>
                <span className="meta">{part.chars.toLocaleString("es")} caracteres</span>
              </li>
            ))}
          </ol>
        )}
        {preview && files.length > 1 && (
          <p className="hint">
            Con dos archivos base, <code>CLAUDE.md</code> importa los dos (siguen vivos al editarlos) y <code>AGENTS.md</code> se genera con
            ambos textos; aplica los cambios cuando edites alguno.
          </p>
        )}
        {preview && preview.length > 0 && (
          <dl className="facts">
            {preview.map((p) => (
              <div key={p.provider} style={{ display: "contents" }}>
                <dt>Se escribe en {providerName[p.provider]}</dt>
                <dd>{p.destinations.map((d) => shortPath(d)).join(" y ")}</dd>
              </div>
            ))}
          </dl>
        )}
        {preview && preview[0]?.text && (
          <details>
            <summary>Ver el texto final que leerá el agente</summary>
            <pre>{preview[0].text}</pre>
          </details>
        )}
      </Section>

      <Section title="Bloques de instrucciones">
        <p className="lead">Cada bloque es una pieza del catálogo con su propio archivo. Su orden y su texto se cambian en su vista.</p>
        <ul className="lz-list">
          <li>
            <button type="button" onClick={onOpen}>
              <span>Instrucciones</span>
              <span className="r">Abrir la lista de bloques</span>
            </button>
          </li>
        </ul>
      </Section>

      <Section title="Instrucciones de este perfil">
        <div className="field">
          <span>Archivo base</span>
          {draft.instructions_file ? (
            <>
              <code>{draft.instructions_file}</code>
              <div className="row-actions">
                <button type="button" onClick={() => setViewing(viewing ? null : draft.instructions_file!)}>
                  {viewing ? "Ocultar archivo" : "Ver archivo"}
                </button>
                <button type="button" onClick={chooseFile}>
                  Cambiar…
                </button>
                <button type="button" className="quiet" onClick={() => update((l) => ({ ...l, instructions_file: null }))}>
                  Quitar
                </button>
              </div>
            </>
          ) : (
            <div className="row-actions">
              <button type="button" onClick={chooseFile}>
                Elegir archivo…
              </button>
            </div>
          )}
          <small className="field-hint">
            Un archivo tuyo (por ejemplo, tu <code>AGENTS.md</code>) que se usa tal cual. Si la política también tiene uno, se combinan.
          </small>
          {viewing && <FileBrowser root={viewing} title="Archivo base" onClose={() => setViewing(null)} />}
        </div>
        <TextField
          label="Texto adicional"
          hint="Se añade después de los archivos base. Admite Markdown."
          multiline
          rows={8}
          value={draft.instructions ?? ""}
          onChange={(text) => update((l) => ({ ...l, instructions: orNull(text) }))}
        />
      </Section>
    </>
  );
}

// ---------------------------------------------------------------- Listas de piezas

/** Lista de piezas del perfil: cada fila abre la vista de la pieza; «Quitar» la saca del
 * borrador (se guarda con «Guardar perfil»). */
function PieceList({
  title,
  lead,
  empty,
  rows,
  addLabel,
  onAdd,
  onOpen,
  onRemove,
}: {
  title: string;
  lead: string;
  empty: string;
  rows: { name: string; detail: string }[];
  addLabel: string;
  onAdd: () => void;
  onOpen: (name: string) => void;
  onRemove: (name: string) => void;
}) {
  return (
    <Section
      title={title}
      actions={
        <button type="button" className="primary" onClick={onAdd}>
          {addLabel}
        </button>
      }
    >
      <p className="lead">{lead}</p>
      {rows.length === 0 ? (
        <Empty>{empty}</Empty>
      ) : (
        <ul className="lz-list with-actions">
          {rows.map((r) => (
            <li key={r.name}>
              <button type="button" onClick={() => onOpen(r.name)}>
                <span>{r.name}</span>
                <span className="r">{r.detail}</span>
              </button>
              <button type="button" className="lz-link muted" aria-label={`Quitar ${r.name} del perfil`} onClick={() => onRemove(r.name)}>
                Quitar
              </button>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

const clientsText = (providers?: Provider[]) => (providers?.length === 1 ? `solo ${providerName[providers[0]]}` : "Claude Code y Codex");

// ---------------------------------------------------------------- Skills

function SkillsTab({
  draft,
  update,
  onImport,
  onOpen,
}: {
  draft: Layer;
  update: (f: (l: Layer) => Layer) => void;
  onImport: () => void;
  onOpen: (name: string) => void;
}) {
  const [index, setIndex] = useState<LibraryIndex | null>(null);
  const [toAdd, setToAdd] = useState("");
  useEffect(() => {
    api.libraryIndex().then(setIndex).catch(() => setIndex({ skills: {}, quarantine: {} }));
  }, []);
  const skills = draft.skills ?? [];
  const personal = index ? Object.values(index.skills).filter((s) => s.scope === "personal") : [];
  const quarantined = index ? Object.values(index.quarantine).map((q) => q.name) : [];
  const available = personal.filter((s) => !skills.some((x) => x.name === s.name));

  const state = (name: string, path?: string | null) => {
    if (path) return "externa";
    if (personal.some((s) => s.name === name)) return "biblioteca";
    if (quarantined.includes(name)) return "cuarentena";
    return index ? "no encontrada" : "";
  };

  return (
    <Section
      title="Skills del perfil"
      actions={
        <button type="button" className="primary" onClick={onImport}>
          Importar nueva skill
        </button>
      }
    >
      {available.length > 0 && (
        <div className="inline-form">
          <label className="field">
            <span>Añadir desde la biblioteca</span>
            <select value={toAdd} onChange={(e) => setToAdd(e.target.value)}>
              <option value="">Elige una skill</option>
              {available.map((s) => (
                <option key={s.name} value={s.name}>
                  {s.name}
                </option>
              ))}
            </select>
          </label>
          <button
            type="button"
            disabled={!toAdd}
            onClick={() => {
              update((l) => ({ ...l, skills: [...(l.skills ?? []), { name: toAdd, path: null }] }));
              setToAdd("");
            }}
          >
            Añadir
          </button>
        </div>
      )}
      {skills.length === 0 ? (
        <Empty>El perfil no usa skills todavía.</Empty>
      ) : (
        <ul className="lz-list with-actions">
          {skills.map((s) => (
            <li key={s.name}>
              <button type="button" onClick={() => onOpen(s.name)}>
                <span>{s.name}</span>
                <span className="r">{state(s.name, s.path)}</span>
              </button>
              <button
                type="button"
                className="lz-link muted"
                aria-label={`Quitar ${s.name} del perfil`}
                onClick={() => update((l) => ({ ...l, skills: (l.skills ?? []).filter((x) => x.name !== s.name) }))}
              >
                Quitar
              </button>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

// ---------------------------------------------------------------- Avanzado

function AdvancedTab({ detail, onSaved }: { detail: ProfileDetail; onSaved: () => void }) {
  const [text, setText] = useState(detail.text);
  const [problems, setProblems] = useState<string[]>([]);
  const [feedback, setFeedback] = useState<Feedback>(null);
  useEffect(() => setText(detail.text), [detail.text]);

  async function save() {
    setFeedback(null);
    const found = await api.validateLayer(text);
    setProblems(found);
    if (found.length > 0) return;
    try {
      await api.saveProfileText(detail.id, text);
      setFeedback({ tone: "success", text: "Guardado." });
      onSaved();
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    }
  }

  return (
    <Section
      title="Vista avanzada (TOML)"
      actions={
        <>
          <button type="button" onClick={async () => setProblems(await api.validateLayer(text))}>
            Validar
          </button>
          <button type="button" className="primary" onClick={save} disabled={text === detail.text}>
            Guardar
          </button>
        </>
      }
    >
      <p className="hint">
        <code>{detail.path}</code>. Guardar desde los formularios regenera este texto y descarta los comentarios escritos a mano.
      </p>
      <textarea className="editor" spellCheck={false} rows={22} value={text} onChange={(e) => setText(e.target.value)} />
      {problems.length > 0 && (
        <Alert tone="danger">
          <strong>No es válido:</strong>
          <ul className="problems">
            {problems.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </Alert>
      )}
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
    </Section>
  );
}

// ---------------------------------------------------------------- Variables declaradas

function EnvTab({ draft, update }: { draft: Layer; update: (f: (l: Layer) => Layer) => void }) {
  const vars = draft.env ?? [];
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const valid = ENV.test(name) && !vars.some((v) => v.name === name);
  return (
    <Section title="Variables que necesita esta configuración">
      <p className="lead">
        Declara las variables que hacen falta (por ejemplo, el token de un servicio interno) con una explicación de dónde conseguirlas.
        Solo se guarda el nombre; el valor se define en «Variables».
      </p>
      <div className="inline-form">
        <TextField label="Nombre" mono placeholder="MI_SERVICIO_TOKEN" value={name} onChange={(v) => setName(v.toUpperCase())} />
        <TextField label="Descripción" value={description} onChange={setDescription} />
        <button
          type="button"
          disabled={!valid}
          onClick={() => {
            const entry: EnvVar = { name, description: orNull(description), required: null };
            update((l) => ({ ...l, env: [...(l.env ?? []), entry] }));
            setName("");
            setDescription("");
          }}
        >
          Añadir
        </button>
      </div>
      {vars.length === 0 ? (
        <Empty>Sin variables declaradas. Las que usan los MCP se detectan solas.</Empty>
      ) : (
        <ul className="rows">
          {vars.map((v) => (
            <li key={v.name} className="row">
              <Badge>{v.required === false ? "opcional" : "necesaria"}</Badge>
              <div className="row-body">
                <code className="row-title">{v.name}</code>
                {v.description && <p>{v.description}</p>}
                <div className="row-actions">
                  <button
                    type="button"
                    onClick={() =>
                      update((l) => ({
                        ...l,
                        env: (l.env ?? []).map((x) => (x.name === v.name ? { ...x, required: x.required === false ? null : false } : x)),
                      }))
                    }
                  >
                    {v.required === false ? "Marcar como necesaria" : "Marcar como opcional"}
                  </button>
                  <button type="button" className="danger" onClick={() => update((l) => ({ ...l, env: (l.env ?? []).filter((x) => x.name !== v.name) }))}>
                    Quitar
                  </button>
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}
