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
import { lang, tr } from "../i18n";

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
        setPolicyName(policy.layer ? policy.layer.meta?.name ?? tr("Política corporativa", "Corporate policy") : null);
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
    setFeedback({ tone: "success", text: tr("Propuesta del asistente aplicada al borrador. Revísala y pulsa «Guardar perfil».", "Assistant proposal applied to the draft. Review it and click “Save profile”.") });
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
      setFeedback({ tone: "success", text: tr("Perfil guardado. Revisa «Cambios» para aplicarlo.", "Profile saved. Review “Changes” to apply it.") });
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

  if (error) return <Alert tone="danger">{tr("No se pudo abrir el perfil: ", "Could not open the profile: ")}{error}</Alert>;
  if (!profiles) return <Busy label={tr("Leyendo perfiles…", "Reading profiles…")} />;
  if (profiles.length === 0 && !policyName) {
    return (
      <Section title="Editor">
        <Empty>{tr("No hay perfiles. Crea uno en «Perfiles».", "There are no profiles. Create one in “Profiles”.")}</Empty>
      </Section>
    );
  }
  if (!detail || !draft || !id) return <Busy label={tr("Abriendo perfil…", "Opening profile…")} />;

  const structured = tab !== "advanced";
  const isPolicy = id === POLICY_ID;
  const wide = tab === "advanced";

  return (
    <div className={wide ? "page" : "page form"}>
      <header className="page-head">
        <div>
          <span className="crumbs">{isPolicy ? tr("Perfiles / Política corporativa", "Profiles / Corporate policy") : tr("Perfiles", "Profiles")}</span>
          <h1>{draft.meta?.name || id}</h1>
          <p className="subtitle">
            {isPolicy
              ? tr("Política corporativa: prevalece sobre cualquier perfil. Expórtala desde «Perfiles» para repartirla.", "Corporate policy: it takes precedence over any profile. Export it from “Profiles” to share it.")
              : profiles.find((p) => p.id === id)?.active
                ? tr(`Perfil activo${policyName ? ` · se combina con la política «${policyName}»` : ""}`, `Active profile${policyName ? ` · combined with the policy “${policyName}”` : ""}`)
                : tr("Perfil inactivo: actívalo en la barra superior para aplicarlo", "Inactive profile: activate it in the top bar to apply it")}
          </p>
        </div>
        <div className="page-head-actions">
          <label className="field inline">
            <span>{tr("Editar", "Edit")}</span>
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
                  {p.active ? tr(" (activo)", " (active)") : ""}
                </option>
              ))}
              {policyName && <option value={POLICY_ID}>{policyName}{tr(" (política)", " (policy)")}</option>}
            </select>
          </label>
          {structured && (
            <button type="button" className="primary" onClick={save} disabled={!dirty || saving} title={dirty ? undefined : tr("Sin cambios que guardar", "No changes to save")}>
              {saving ? tr("Guardando…", "Saving…") : dirty ? tr("Guardar perfil", "Save profile") : tr("Guardado", "Saved")}
            </button>
          )}
        </div>
      </header>
      <Tabs
        current={tab}
        onChange={setTab}
        idPrefix="ed"
        label={tr("Secciones de los ajustes del perfil", "Sections of the profile settings")}
        tabs={[
          { id: "general", label: "General" },
          { id: "instructions", label: tr("Instrucciones", "Instructions") },
          { id: "agents", label: tr(`Subagentes ${draft.agents?.length ?? 0}`, `Subagents ${draft.agents?.length ?? 0}`) },
          { id: "mcp", label: `MCP ${draft.mcp?.length ?? 0}` },
          { id: "skills", label: `Skills ${draft.skills?.length ?? 0}` },
          { id: "hooks", label: `Hooks ${draft.hooks?.length ?? 0}` },
          { id: "env", label: `Variables ${draft.env?.length ?? 0}` },
          { id: "advanced", label: tr("Avanzado", "Advanced") },
        ]}
      />
      {pendingSwitch && (
        <div className="confirm" role="group" aria-label={tr("Cambios sin guardar", "Unsaved changes")}>
          <p>{tr("Hay cambios sin guardar en este perfil. ¿Descartarlos y abrir el otro?", "This profile has unsaved changes. Discard them and open the other one?")}</p>
          <div className="confirm-actions">
            <button type="button" onClick={() => setPendingSwitch(null)}>
              {tr("Seguir editando", "Keep editing")}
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
              {tr("Descartar y cambiar", "Discard and switch")}
            </button>
          </div>
        </div>
      )}
      {pendingOpen && (
        <div className="confirm" role="group" aria-label={tr("Cambios sin guardar", "Unsaved changes")}>
          <p>{tr("Hay cambios sin guardar en los ajustes del perfil.", "The profile settings have unsaved changes.")}</p>
          <div className="confirm-actions">
            <button type="button" autoFocus onClick={() => setPendingOpen(null)}>
              {tr("Seguir aquí", "Stay here")}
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
              {tr("Descartar", "Discard")}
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
              {tr("Guardar", "Save")}
            </button>
          </div>
        </div>
      )}
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
      {externalChange && (
        <div className="confirm" role="group" aria-label={tr("Perfil guardado desde el asistente", "Profile saved from the assistant")}>
          <p>{tr("El asistente guardó cambios en este perfil y aquí tienes cambios sin guardar.", "The assistant saved changes to this profile and you have unsaved changes here.")}</p>
          <div className="confirm-actions">
            <button type="button" onClick={() => setExternalChange(false)}>
              {tr("Mantener mi borrador", "Keep my draft")}
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => {
                setExternalChange(false);
                load(id);
              }}
            >
              {tr("Recargar y descartar mi borrador", "Reload and discard my draft")}
            </button>
          </div>
        </div>
      )}
      {dirty && structured && <p className="hint">{tr("Hay cambios sin guardar.", "There are unsaved changes.")}</p>}

      <div role="tabpanel" id={`ed-${tab}`} aria-labelledby={`ed-tab-${tab}`}>
        {tab === "general" && <GeneralTab draft={draft} update={update} onOpen={open} />}
        {tab === "instructions" && <InstructionsTab id={id} draft={draft} update={update} onOpen={() => open("instructions")} />}
        {tab === "agents" && (
          <PieceList
            title={tr("Subagentes", "Subagents")}
            lead={tr("Un subagente es un asistente especializado al que el agente principal delega una tarea concreta. Pulsa uno para ver y editar su archivo.", "A subagent is a specialized assistant that the main agent delegates a specific task to. Click one to view and edit its file.")}
            empty={tr("Sin subagentes. Añade uno desde el catálogo para que el orquestador pueda delegar tareas concretas.", "No subagents. Add one from the catalog so the orchestrator can delegate specific tasks.")}
            rows={(draft.agents ?? []).map((a) => ({ name: a.name, detail: clientsText(a.providers) }))}
            addLabel={tr("Añadir desde el catálogo", "Add from the catalog")}
            onAdd={onAddPiece}
            onOpen={(name) => open(`agent:${name}`)}
            onRemove={(name) => update((l) => ({ ...l, agents: (l.agents ?? []).filter((a) => a.name !== name) }))}
          />
        )}
        {tab === "mcp" && (
          <PieceList
            title={tr("Servidores MCP", "MCP servers")}
            lead={tr("Las credenciales se indican por el nombre de una variable de entorno; Reins nunca guarda su valor. Pulsa uno para ver y editar su archivo.", "Credentials are given as the name of an environment variable; Reins never stores the value. Click one to view and edit its file.")}
            empty={tr("Sin servidores MCP.", "No MCP servers.")}
            rows={(draft.mcp ?? []).map((m) => ({ name: m.name, detail: `${m.type} · ${clientsText(m.providers)}` }))}
            addLabel={tr("Añadir desde el catálogo", "Add from the catalog")}
            onAdd={onAddPiece}
            onOpen={(name) => open(`mcp:${name}`)}
            onRemove={(name) => update((l) => ({ ...l, mcp: (l.mcp ?? []).filter((m) => m.name !== name) }))}
          />
        )}
        {tab === "skills" && <SkillsTab draft={draft} update={update} onImport={() => onImportSkill(id)} onOpen={(name) => open(`skill:${name}`)} />}
        {tab === "hooks" && (
          <PieceList
            title="Hooks"
            lead={tr("Comandos que el cliente ejecuta en un evento. Reins solo gestiona los suyos: los hooks de otras herramientas se conservan.", "Commands the client runs on an event. Reins only manages its own: hooks from other tools are kept.")}
            empty={tr("Sin hooks propios.", "No hooks of its own.")}
            rows={(draft.hooks ?? []).map((h) => ({ name: h.name, detail: `${h.event} · ${clientsText(h.providers)}` }))}
            addLabel={tr("Añadir desde el catálogo", "Add from the catalog")}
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
      <Section title={tr("Datos del perfil", "Profile details")}>
        <div className="stack-fields">
          <TextField
            label={tr("Nombre", "Name")}
            value={draft.meta?.name ?? ""}
            onChange={(name) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), name } }))}
          />
          <TextField
            label={tr("Descripción", "Description")}
            value={draft.meta?.description ?? ""}
            onChange={(description) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), description: orNull(description) } }))}
          />
          <TextField
            label={tr("Versión", "Version")}
            value={draft.meta?.version ?? ""}
            placeholder="1.0.0"
            hint={tr("MAYOR.MENOR.PARCHE. Súbela al publicar cambios: Reins avisa si alguien importa una versión anterior.", "MAJOR.MINOR.PATCH. Raise it when you publish changes: Reins warns if someone imports an earlier version.")}
            onChange={(version) => update((l) => ({ ...l, meta: { ...emptyMeta(l.meta), version: orNull(version) } }))}
          />
        </div>
      </Section>

      <Section title={tr("Clientes de destino", "Target clients")}>
        <ProviderChecks legend={tr("Este perfil se instala en", "This profile is installed in")} value={draft.providers ?? []} onChange={(providers) => update((l) => ({ ...l, providers: providers.length ? providers : null }))} />
      </Section>

      <PrivacySection draft={draft} update={update} />

      <Section title={tr("Agente principal", "Main agent")}>
        <p className="lead">{tr("Su modelo, su esfuerzo y la delegación se ajustan en su propia vista.", "Its model, effort and delegation are set in its own view.")}</p>
        <ul className="lz-list">
          <li>
            <button type="button" onClick={() => onOpen("main")}>
              <span>{tr("Agente principal", "Main agent")}</span>
              <span className="r">{tr("Abrir su vista", "Open its view")}</span>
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
    label: tr("No enviar métricas de uso", "Do not send usage metrics"),
    hint: tr("Claude Code y Codex. En Claude Code también deja de recibir funciones en pruebas.", "Claude Code and Codex. In Claude Code it also stops receiving features being tested."),
  },
  {
    field: "disable_reports",
    label: tr("No enviar errores ni comentarios", "Do not send errors or feedback"),
    hint: tr("Claude Code deja de enviar errores; Codex, el comando de comentarios.", "Claude Code stops sending errors; Codex, the feedback command."),
  },
  {
    field: "disable_nonessential_traffic",
    label: tr("Cortar todo el tráfico no esencial de Claude Code", "Cut all of Claude Code's nonessential traffic"),
    hint: tr("También apaga sus actualizaciones automáticas y el control remoto: tendrás que actualizarlo tú. Codex no tiene equivalente.", "It also turns off its automatic updates and remote control: you will have to update it yourself. Codex has no equivalent."),
  },
];

/** Qué envían los clientes a sus fabricantes. Desmarcar equivale a no decir nada. */
function PrivacySection({ draft, update }: { draft: Layer; update: (f: (l: Layer) => Layer) => void }) {
  return (
    <Section title={tr("Privacidad de los clientes", "Client privacy")}>
      <p className="lead">
        {tr("Reins no envía nada. Esto ajusta lo que Claude Code y Codex mandan a sus fabricantes. Si la política corporativa ya apaga algo, sigue apagado aunque aquí no lo marques.", "Reins sends nothing. This controls what Claude Code and Codex send to their makers. If the corporate policy already turns something off, it stays off even if you do not check it here.")}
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

const ORIGIN_TEXT: Record<string, string> = { corporate: tr("Política corporativa", "Corporate policy"), personal: tr("Perfil personal", "Personal profile") };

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
      <Section title={tr("Cómo se forman las instrucciones", "How the instructions are built")}>
        <p className="lead">
          {tr("Cada cliente lee unas instrucciones al empezar (", "Each client reads some instructions at the start (")}<code>CLAUDE.md</code>{tr(" en Claude Code y ", " in Claude Code and ")}<code>AGENTS.md</code>{tr(" en Codex). Reins las arma juntando la política corporativa y este perfil, siempre en este orden: primero lo corporativo y después lo tuyo. Nada se descarta.", " in Codex). Reins builds them by joining the corporate policy and this profile, always in this order: corporate first, then yours. Nothing is discarded.")}
        </p>
        {error && <Alert tone="danger">{error}</Alert>}
        {!preview && !error && <Busy label={tr("Calculando…", "Working it out…")} />}
        {preview && parts.length === 0 && <Empty>{tr("Todavía no hay instrucciones ni en la política ni en este perfil.", "There are no instructions yet, either in the policy or in this profile.")}</Empty>}
        {parts.length > 0 && (
          <ol className="composition">
            {parts.map((part, i) => (
              <li key={`${part.origin}-${part.kind}-${i}`} className="composition-part">
                <span className="step">{i + 1}</span>
                <span>
                  <strong>{ORIGIN_TEXT[part.origin]}</strong> · {part.kind === "file" ? tr("archivo base", "base file") : tr("texto escrito aquí", "text written here")}
                  {part.path && (
                    <>
                      {" "}
                      <code>{shortPath(part.path)}</code>
                    </>
                  )}
                  {part.missing && <Badge tone="danger">{tr("no existe", "does not exist")}</Badge>}
                </span>
                <span className="meta">{part.chars.toLocaleString(lang())}{tr(" caracteres", " characters")}</span>
              </li>
            ))}
          </ol>
        )}
        {preview && files.length > 1 && (
          <p className="hint">
            {tr("Con dos archivos base, ", "With two base files, ")}<code>CLAUDE.md</code>{tr(" importa los dos (siguen vivos al editarlos) y ", " imports both (they stay live as you edit them) and ")}<code>AGENTS.md</code>{tr(" se genera con ambos textos; aplica los cambios cuando edites alguno.", " is generated with both texts; apply the changes when you edit either one.")}
          </p>
        )}
        {preview && preview.length > 0 && (
          <dl className="facts">
            {preview.map((p) => (
              <div key={p.provider} style={{ display: "contents" }}>
                <dt>{tr("Se escribe en ", "Written to ")}{providerName[p.provider]}</dt>
                <dd>{p.destinations.map((d) => shortPath(d)).join(tr(" y ", " and "))}</dd>
              </div>
            ))}
          </dl>
        )}
        {preview && preview[0]?.text && (
          <details>
            <summary>{tr("Ver el texto final que leerá el agente", "See the final text the agent will read")}</summary>
            <pre>{preview[0].text}</pre>
          </details>
        )}
      </Section>

      <Section title={tr("Bloques de instrucciones", "Instruction blocks")}>
        <p className="lead">{tr("Cada bloque es una pieza del catálogo con su propio archivo. Su orden y su texto se cambian en su vista.", "Each block is a catalog piece with its own file. Its order and text are changed in its view.")}</p>
        <ul className="lz-list">
          <li>
            <button type="button" onClick={onOpen}>
              <span>{tr("Instrucciones", "Instructions")}</span>
              <span className="r">{tr("Abrir la lista de bloques", "Open the list of blocks")}</span>
            </button>
          </li>
        </ul>
      </Section>

      <Section title={tr("Instrucciones de este perfil", "Instructions for this profile")}>
        <div className="field">
          <span>{tr("Archivo base", "Base file")}</span>
          {draft.instructions_file ? (
            <>
              <code>{draft.instructions_file}</code>
              <div className="row-actions">
                <button type="button" onClick={() => setViewing(viewing ? null : draft.instructions_file!)}>
                  {viewing ? tr("Ocultar archivo", "Hide file") : tr("Ver archivo", "View file")}
                </button>
                <button type="button" onClick={chooseFile}>
                  {tr("Cambiar…", "Change…")}
                </button>
                <button type="button" className="quiet" onClick={() => update((l) => ({ ...l, instructions_file: null }))}>
                  {tr("Quitar", "Remove")}
                </button>
              </div>
            </>
          ) : (
            <div className="row-actions">
              <button type="button" onClick={chooseFile}>
                {tr("Elegir archivo…", "Choose file…")}
              </button>
            </div>
          )}
          <small className="field-hint">
            {tr("Un archivo tuyo (por ejemplo, tu ", "A file of yours (for example, your ")}<code>AGENTS.md</code>{tr(") que se usa tal cual. Si la política también tiene uno, se combinan.", ") used as is. If the policy also has one, they are combined.")}
          </small>
          {viewing && <FileBrowser root={viewing} title={tr("Archivo base", "Base file")} onClose={() => setViewing(null)} />}
        </div>
        <TextField
          label={tr("Texto adicional", "Additional text")}
          hint={tr("Se añade después de los archivos base. Admite Markdown.", "Added after the base files. Supports Markdown.")}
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
              <button type="button" className="lz-link muted" aria-label={tr(`Quitar ${r.name} del perfil`, `Remove ${r.name} from the profile`)} onClick={() => onRemove(r.name)}>
                {tr("Quitar", "Remove")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

const clientsText = (providers?: Provider[]) => (providers?.length === 1 ? tr(`solo ${providerName[providers[0]]}`, `only ${providerName[providers[0]]}`) : tr("Claude Code y Codex", "Claude Code and Codex"));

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
    if (path) return tr("externa", "external");
    if (personal.some((s) => s.name === name)) return tr("biblioteca", "library");
    if (quarantined.includes(name)) return tr("cuarentena", "quarantine");
    return index ? tr("no encontrada", "not found") : "";
  };

  return (
    <Section
      title={tr("Skills del perfil", "Skills in the profile")}
      actions={
        <button type="button" className="primary" onClick={onImport}>
          {tr("Importar nueva skill", "Import new skill")}
        </button>
      }
    >
      {available.length > 0 && (
        <div className="inline-form">
          <label className="field">
            <span>{tr("Añadir desde la biblioteca", "Add from the library")}</span>
            <select value={toAdd} onChange={(e) => setToAdd(e.target.value)}>
              <option value="">{tr("Elige una skill", "Choose a skill")}</option>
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
            {tr("Añadir", "Add")}
          </button>
        </div>
      )}
      {skills.length === 0 ? (
        <Empty>{tr("El perfil no usa skills todavía.", "The profile does not use any skills yet.")}</Empty>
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
                aria-label={tr(`Quitar ${s.name} del perfil`, `Remove ${s.name} from the profile`)}
                onClick={() => update((l) => ({ ...l, skills: (l.skills ?? []).filter((x) => x.name !== s.name) }))}
              >
                {tr("Quitar", "Remove")}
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
      setFeedback({ tone: "success", text: tr("Guardado.", "Saved.") });
      onSaved();
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    }
  }

  return (
    <Section
      title={tr("Vista avanzada (TOML)", "Advanced view (TOML)")}
      actions={
        <>
          <button type="button" onClick={async () => setProblems(await api.validateLayer(text))}>
            {tr("Validar", "Validate")}
          </button>
          <button type="button" className="primary" onClick={save} disabled={text === detail.text}>
            {tr("Guardar", "Save")}
          </button>
        </>
      }
    >
      <p className="hint">
        <code>{detail.path}</code>{tr(". Guardar desde los formularios regenera este texto y descarta los comentarios escritos a mano.", ". Saving from the forms regenerates this text and discards comments written by hand.")}
      </p>
      <textarea className="editor" spellCheck={false} rows={22} value={text} onChange={(e) => setText(e.target.value)} />
      {problems.length > 0 && (
        <Alert tone="danger">
          <strong>{tr("No es válido:", "Not valid:")}</strong>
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
    <Section title={tr("Variables que necesita esta configuración", "Variables this configuration needs")}>
      <p className="lead">
        {tr("Declara las variables que hacen falta (por ejemplo, el token de un servicio interno) con una explicación de dónde conseguirlas. Solo se guarda el nombre; el valor se define en «Variables».", "Declare the variables that are needed (for example, the token of an internal service) with an explanation of where to get them. Only the name is stored; the value is set in “Variables”.")}
      </p>
      <div className="inline-form">
        <TextField label={tr("Nombre", "Name")} mono placeholder={tr("MI_SERVICIO_TOKEN", "MY_SERVICE_TOKEN")} value={name} onChange={(v) => setName(v.toUpperCase())} />
        <TextField label={tr("Descripción", "Description")} value={description} onChange={setDescription} />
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
          {tr("Añadir", "Add")}
        </button>
      </div>
      {vars.length === 0 ? (
        <Empty>{tr("Sin variables declaradas. Las que usan los MCP se detectan solas.", "No variables declared. The ones MCP servers use are detected automatically.")}</Empty>
      ) : (
        <ul className="rows">
          {vars.map((v) => (
            <li key={v.name} className="row">
              <Badge>{v.required === false ? tr("opcional", "optional") : tr("necesaria", "required")}</Badge>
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
                    {v.required === false ? tr("Marcar como necesaria", "Mark as required") : tr("Marcar como opcional", "Mark as optional")}
                  </button>
                  <button type="button" className="danger" onClick={() => update((l) => ({ ...l, env: (l.env ?? []).filter((x) => x.name !== v.name) }))}>
                    {tr("Quitar", "Remove")}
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
