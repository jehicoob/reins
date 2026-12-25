// Vista de pieza (docs/spec/20-vista-pieza.md; propuesta docs/design/proposals/2026-12-02-
// vista-pieza.md): sustituye al Inspector en el mismo hueco. Un clic en un nodo abre aquí la
// pieza, lista para editar, en un panel ancho a la derecha que se puede llevar a pantalla
// completa (y que por debajo de 1100 px se abre en pantalla completa).
//
// Este módulo es el marco y el reparto por tipo: la pieza con archivo (`PieceEditor`), el
// agente principal, el nodo «Instrucciones», los grupos, lo que está fuera de Reins y la ficha
// de un conflicto.

import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, errorText } from "../api";
import { Tabs } from "../components";
import { POLICY_ID } from "../types";
import type { Layer, NativeDefaults, Provider } from "../types";
import { DelegationSection, OrchestratorSection } from "../views/orchestrator";
import type { EditorContext } from "../views/orchestrator";
import { Code } from "./Code";
import { Icon } from "./Icon";
import { childrenAsNodes } from "./graph";
import type { GraphNode } from "./graph";
import type { MenuItem } from "./Menus";
import { OutTab, PieceEditor } from "./PieceEditor";
import { client, ExitConfirm, layerName, MarkNotes, modelText, OriginBlock, originText, PieceHead, ProbeBlock, Row, useInstructionBlocks } from "./pieceParts";
import { Elapsed, tildePath } from "../components";
import type { InspectTarget, PieceEnv } from "./pieceParts";
import { usePieceFiles } from "./usePieceFiles";

export type { InspectTarget, PieceActions, PieceEnv, PieceFrom, PieceHandle, PieceIncoming, ProbeState } from "./pieceParts";

/** Ancho del panel según la ventana (§11): 640 px desde 1280, 560 px entre 1100 y 1279. */
export const pieceWidth = (windowWidth: number) => (windowWidth >= 1280 ? 640 : 560);

export function PieceView({ target, env }: { target: InspectTarget; env: PieceEnv }) {
  const full = env.full && !env.sheet;
  const key = target.type === "conflict" ? `c:${target.conflict.subjects.join("|")}` : target.id;
  const classes = ["lz-panel", "lz-side", "lz-piece", full ? "full" : "", env.sheet ? "sheet" : ""].filter(Boolean).join(" ");
  return (
    <aside className={classes} role={full ? "region" : undefined} aria-labelledby="pv-title">
      {/* Cambiar de pieza no repite la entrada del panel: solo funde el contenido (§13). */}
      <div key={key} className="lz-piece-in">
        <Body target={target} env={env} />
      </div>
    </aside>
  );
}

function Body({ target, env }: { target: InspectTarget; env: PieceEnv }) {
  if (target.type === "conflict") return <ConflictView env={env} target={target} />;
  const { id } = target;
  if (id === "main") return <MainView env={env} initialTab={target.tab} />;
  if (id === "instructions") return <InstructionsView env={env} initialTab={target.tab} />;
  if (id.startsWith("instr:")) return <PieceEditor env={env} node={null} kind="instructions" name={id.slice("instr:".length)} initialTab={target.tab} incoming={target.incoming} />;
  const node = env.model.nodes[id];
  if (!node) return <MissingView env={env} />;
  if (node.kind === "group") return <GroupView env={env} node={node} />;
  if (node.foreign || node.data.kind === "external" || node.data.kind === "plugin" || node.data.kind === "foreign-hook") return <ForeignView env={env} node={node} />;
  if (node.kind === "agent" || node.kind === "skill" || node.kind === "mcp" || node.kind === "hook") {
    return <PieceEditor env={env} node={node} kind={node.kind} name={node.name} initialTab={target.tab} incoming={target.incoming} />;
  }
  return <MissingView env={env} />;
}

/** Registra `Esc` y `⌘S` para las variantes sin guardado propio. */
function useSimpleHandle(env: PieceEnv, save?: () => void) {
  const saveRef = useRef(save);
  saveRef.current = save;
  useEffect(() => {
    env.register({
      escape: () => {
        if (env.exit) env.onExitCancel();
        else if (env.full && !env.narrow) env.setFull(false);
        else env.onClose();
      },
      save: () => saveRef.current?.(),
    });
    return () => env.register(null);
  }, [env]);
}

function useTitleFocus(dep: unknown) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
  }, [dep]);
  return title;
}

/** La pieza ya no existe en el lienzo (se quitó o cambió de perfil). */
function MissingView({ env }: { env: PieceEnv }) {
  const title = useTitleFocus(0);
  useSimpleHandle(env);
  return (
    <>
      <PieceHead env={env} title="Pieza no encontrada" meta="" titleRef={title} menu={[]} menuLabel="" />
      <div className="lz-pb">
        <p className="lz-lead">Esta pieza ya no está en lo que se está editando.</p>
      </div>
    </>
  );
}

// ---------------------------------------------------------------- conflicto

function ConflictView({ env, target }: { env: PieceEnv; target: Extract<InspectTarget, { type: "conflict" }> }) {
  const c = target.conflict;
  const title = useTitleFocus(c.subjects.join("|"));
  useSimpleHandle(env);
  const first = env.model.nodes[c.subjects[0]] ?? null;
  const name = c.kind === "overlap" ? "Se solapan" : c.kind === "hook-event" ? "Mismo evento" : c.kind === "mcp-duplicate" ? "Servidores duplicados" : c.kind === "name-clash" ? "Mismo nombre" : "Delegación sin destino";
  return (
    <>
      <PieceHead env={env} title={name} meta={`Conflicto · ${c.providers.map((p) => client[p]).join(" y ")}`} titleRef={title} menu={[]} menuLabel="" />
      <div className="lz-pb">
        <p className="lz-lead">{c.message}</p>
        {target.resolved && (
          <div className="lz-note ok plain">
            <Icon name="check" />
            <div className="grow">La propuesta del asistente lo resuelve.</div>
          </div>
        )}
        {c.detail.length > 0 && (
          <dl className="lz-kv">
            {c.detail.map((d, i) => {
              const [k, ...v] = d.split(": ");
              return v.length ? <Row key={i} k={k} v={<span className="lz-mono">{v.join(": ")}</span>} /> : <Row key={i} k="Evidencia" v={d} />;
            })}
          </dl>
        )}
        <div className="lz-block">
          <h3>Cómo se resuelve</h3>
          <p className="lz-lead">{c.hint}</p>
        </div>
        <div className="lz-actions">
          {!target.resolved && (
            <button type="button" className="lz-btn primary" disabled={!!env.askBlocked} title={env.askBlocked ?? undefined} onClick={() => env.actions.ask(first, c)}>
              Resolver con el asistente
            </button>
          )}
          {c.subjects
            .filter((s) => env.model.nodes[s])
            .map((s) => (
              <button key={s} type="button" className="lz-link" onClick={() => env.actions.open(s)}>
                Abrir {env.model.nodes[s].name}
              </button>
            ))}
        </div>
        {c.kind === "overlap" && <p className="lz-hint">Es una similitud entre descripciones: puede solaparse, no es una certeza.</p>}
      </div>
    </>
  );
}

// ---------------------------------------------------------------- grupo

function GroupView({ env, node }: { env: PieceEnv; node: GraphNode }) {
  const title = useTitleFocus(node.id);
  useSimpleHandle(env);
  const [filter, setFilter] = useState("");
  const [onlyFlagged, setOnlyFlagged] = useState(false);
  const forClient = (p: Provider) => env.filter === "both" || p === env.filter;
  const kids = node.children.map((id) => env.model.nodes[id]).filter((k) => k && k.clients.some(forClient));
  const flagged = kids.filter((k) => k.marks.length > 0);
  const shown = kids.filter((k) => !onlyFlagged || k.marks.length > 0).filter((k) => !filter || k.name.toLowerCase().includes(filter.toLowerCase()));
  const label = node.data.kind === "group" && node.data.of === "hooks" ? "Hooks" : "Skills";
  const menu: MenuItem[] = childrenAsNodes(node) ? [{ kind: "item", label: env.expanded.has(node.id) ? "Plegar en el lienzo" : "Desplegar en el lienzo", run: () => env.actions.toggleGroup(node.id) }] : [];
  return (
    <>
      <PieceHead
        env={env}
        title={node.name}
        meta={node.data.kind === "group" && node.data.of === "skills" ? "Grupo · se cargan cuando encajan con su descripción" : "Grupo · se ejecutan en eventos del cliente"}
        titleRef={title}
        menu={menu}
        menuLabel={`Más acciones de ${node.name}`}
      />
      <div className="lz-pb">
        <MarkNotes node={node} env={env} />
        {(kids.length > 8 || flagged.length > 0) && (
          <div className="lz-group-tools">
            {kids.length > 8 && (
              <div className="lz-form">
                <label htmlFor="pv-group-filter" className="lz-sr">
                  Filtrar
                </label>
                <input id="pv-group-filter" placeholder={`Filtrar ${kids.length}…`} value={filter} onChange={(e) => setFilter(e.target.value)} />
              </div>
            )}
            {flagged.length > 0 && (
              <button type="button" className="lz-btn" aria-pressed={onlyFlagged} onClick={() => setOnlyFlagged((v) => !v)}>
                Con avisos ({flagged.length})
              </button>
            )}
          </div>
        )}
        {shown.length === 0 && <p className="lz-hint">Nada que coincida.</p>}
        <ul className="lz-list">
          {shown.slice(0, 200).map((k) => (
            <li key={k.id}>
              <button type="button" onClick={() => env.actions.open(k.id, { kind: "parent", id: node.id, label })}>
                <span>{k.name}</span>
                <span className="r">{k.marks[0]?.label ?? (k.proposal ? `Propuesta · ${k.proposal}` : k.overridden ? "Gana la política" : k.foreign ? "Fuera de Reins" : layerName(k))}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}

// ---------------------------------------------------------------- fuera de Reins

function ForeignView({ env, node }: { env: PieceEnv; node: GraphNode }) {
  const title = useTitleFocus(node.id);
  useSimpleHandle(env);
  const [text, setText] = useState<string | null | undefined>(undefined);
  const [tab, setTab] = useState("file");
  const where: [Provider, string][] = node.data.kind === "external" ? (Object.entries(node.data.where) as [Provider, string][]) : [];
  useEffect(() => {
    if (!where[0]) return;
    api
      .browsePreview(where[0][1], "")
      .then((p) => setText(p.text))
      .catch(() => setText(null));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [node.id]);
  const what = node.data.kind === "external" ? { agent: "Subagente", mcp: "MCP", skill: "Skill" }[node.data.what] : node.data.kind === "plugin" ? "Plugin" : "Hook";
  const probeable = ["agent", "mcp", "skill", "plugin"].includes(node.kind) && env.status.detections.some((d) => d.binary);
  const rows: [string, ReactNode][] =
    node.data.kind === "plugin"
      ? [["Cliente", client[node.data.provider]], ["Identificador", <span className="lz-mono">{node.data.plugin}</span>]]
      : node.data.kind === "foreign-hook"
        ? [["Evento", <span className="lz-mono">{node.data.event}</span>], ...node.data.detail.map((d): [string, ReactNode] => ["Detalle", <span className="lz-mono">{d}</span>])]
        : where.map(([p, path]): [string, ReactNode] => [client[p], <span className="lz-mono">{tildePath(path)}</span>]);
  const menu: MenuItem[] = [
    ...(where[0] ? [{ kind: "item", label: "Mostrar en Finder", run: () => api.revealPath(where[0][1]).catch(() => undefined) } as MenuItem] : []),
    ...(probeable ? [{ kind: "item", label: "Probar", run: () => env.actions.probe(node) } as MenuItem] : []),
  ];
  return (
    <>
      <PieceHead env={env} title={node.name} meta={`${what} · ${node.data.kind === "plugin" ? "No gestionado" : "Fuera de Reins"}`} titleRef={title} menu={menu} menuLabel={`Más acciones de ${node.name}`} />
      <div className="lz-piece-sum">
        <div className="lz-note plain">
          <Icon name="lock" />
          <div className="grow">
            {node.data.kind === "plugin" ? "Lo instalaste fuera de Reins. Reins lo ve, no lo gestiona." : "Está instalado sin pasar por Reins: el cliente lo carga, pero Reins no lo gestiona."}
          </div>
        </div>
        <dl className="lz-kv">
          {rows.map(([k, v], i) => (
            <Row key={i} k={k} v={v} />
          ))}
        </dl>
        <ProbeBlock node={node} env={env} />
      </div>
      {where[0] && <Tabs tabs={[{ id: "file", label: "Archivo" }]} current={tab} onChange={setTab} idPrefix="pv" label={`Secciones de ${node.name}`} />}
      <div className="lz-pb" id="pv-file" role={where[0] ? "tabpanel" : undefined} aria-labelledby={where[0] ? "pv-tab-file" : undefined}>
        {where[0] &&
          (text === undefined ? (
            <p className="lz-hint">Leyendo el archivo…</p>
          ) : text === null ? (
            <p className="lz-hint">Sin vista previa: es una carpeta o un archivo binario.</p>
          ) : (
            <Code lines={text.split("\n").map((t) => ({ text: t, op: " " as const }))} label={`Archivo de ${node.name} (solo lectura)`} />
          ))}
      </div>
      <div className="lz-pf">
        <span className="state">Solo lectura</span>
        {node.data.kind === "external" ? (
          <button type="button" className="lz-btn primary" onClick={() => env.actions.openSheet("adopt")}>
            Adoptar…
          </button>
        ) : (
          probeable && (
            <button type="button" className="lz-btn primary" onClick={() => env.actions.probe(node)}>
              Probar
            </button>
          )
        )}
      </div>
    </>
  );
}

// ---------------------------------------------------------------- instrucciones (lista de bloques)

function InstructionsView({ env, initialTab }: { env: PieceEnv; initialTab?: string }) {
  const title = useTitleFocus("instructions");
  useSimpleHandle(env);
  const node = env.model.nodes.instructions ?? null;
  const [tab, setTab] = useState(initialTab === "out" ? "out" : "list");
  const [drag, setDrag] = useState<string | null>(null);
  const out = usePieceFiles("instructions", env.plan, true);
  const [reload, setReload] = useState(0);
  const { blocks, setBlocks, error, setError } = useInstructionBlocks(env.target, reload);

  const own = (blocks ?? []).filter((b) => !b.locked);
  const reorder = async (names: string[]) => {
    setBlocks((bs) => (bs ? [...bs.filter((b) => b.locked), ...names.map((n) => bs.find((b) => b.name === n)!)] : bs));
    try {
      await api.editComposition(env.target, { op: "reorder", list: "instructions", agent: null, names });
      env.actions.changed("Orden de las instrucciones guardado. Falta aplicar.");
    } catch (err) {
      setError(errorText(err));
      setReload((r) => r + 1);
    }
  };
  const move = (name: string, delta: number) => {
    const names = own.map((b) => b.name);
    const i = names.indexOf(name);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= names.length) return;
    [names[i], names[j]] = [names[j], names[i]];
    void reorder(names);
  };

  return (
    <>
      <PieceHead env={env} title="Instrucciones" meta="CLAUDE.md · AGENTS.md" titleRef={title} menu={[]} menuLabel="" />
      <div className="lz-piece-sum">
        {node && <MarkNotes node={node} env={env} />}
        <p className="lz-hint" style={{ marginTop: 0 }}>
          Lo que recibe el agente al empezar. Primero la política, después tu perfil: se suman, no se anulan.
        </p>
      </div>
      <Tabs
        tabs={[
          { id: "list", label: "Bloques" },
          { id: "out", label: "Lo que se escribe" },
        ]}
        current={tab}
        onChange={setTab}
        idPrefix="pv"
        label="Secciones de Instrucciones"
      />
      <div className="lz-pb" id={`pv-${tab}`} role="tabpanel" aria-labelledby={`pv-tab-${tab}`}>
        {tab === "out" ? (
          <OutTab out={out} literal={() => false} onCompare={env.actions.compare} onBringDisk={() => undefined} emptyText="No hay archivos de instrucciones con este perfil." />
        ) : error ? (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">{error}</div>
          </div>
        ) : !blocks ? (
          <p className="lz-hint" role="status">
            Leyendo los bloques…
          </p>
        ) : blocks.length === 0 ? (
          <p className="lz-lead">Este perfil no usa bloques de instrucciones. Añádelos desde el catálogo.</p>
        ) : (
          <>
            <ul className="lz-list lz-order" aria-label="Bloques en orden de carga">
              {blocks.map((b, i) => (
                <li
                  key={b.name}
                  draggable={!b.locked}
                  className={drag === b.name ? "dragging" : undefined}
                  onDragStart={() => setDrag(b.name)}
                  onDragEnd={() => setDrag(null)}
                  onDragOver={(e) => !b.locked && drag && e.preventDefault()}
                  onDrop={() => {
                    if (!drag || drag === b.name || b.locked) return;
                    const names = own.map((x) => x.name).filter((n) => n !== drag);
                    names.splice(names.indexOf(b.name), 0, drag);
                    setDrag(null);
                    void reorder(names);
                  }}
                >
                  <span className="grip" aria-hidden="true">
                    {b.locked ? <Icon name="lock" /> : <Icon name="grip" />}
                  </span>
                  <button
                    type="button"
                    aria-keyshortcuts={b.locked ? undefined : "Alt+ArrowUp Alt+ArrowDown"}
                    onKeyDown={(e) => {
                      if (!e.altKey || b.locked || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
                      e.preventDefault();
                      move(b.name, e.key === "ArrowUp" ? -1 : 1);
                    }}
                    onClick={() => env.actions.open(`instr:${b.name}`, { kind: "parent", id: "instructions", label: "Instrucciones" })}
                  >
                    <span>
                      {i + 1}. {b.name}
                    </span>
                    <span className="r">{b.locked ? "Política · solo lectura" : "Perfil"}</span>
                  </button>
                </li>
              ))}
            </ul>
            {own.length > 1 && <p className="lz-hint">Arrastra el asa u usa Opción + ↑/↓ para cambiar el orden de los bloques de tu perfil.</p>}
          </>
        )}
      </div>
    </>
  );
}

// ---------------------------------------------------------------- agente principal

function MainView({ env, initialTab }: { env: PieceEnv; initialTab?: string }) {
  const title = useTitleFocus("main");
  const node = env.model.nodes.main;
  const [tab, setTab] = useState(initialTab === "out" ? "out" : "settings");
  const [saved, setSaved] = useState<Layer | null>(null);
  const [draft, setDraft] = useState<Layer | null>(null);
  const [policy, setPolicy] = useState<Layer | null>(null);
  const [defaults, setDefaults] = useState<NativeDefaults | null>(null);
  const [models, setModels] = useState<Partial<Record<Provider, string[]>>>({});
  const [error, setError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState<number | null>(null);
  const [reload, setReload] = useState(0);
  const [origin, setOrigin] = useState(false);
  const [announce, setAnnounce] = useState("");
  const out = usePieceFiles("main", env.plan, true);
  const isPolicy = env.target === POLICY_ID;

  useEffect(() => {
    let cancelled = false;
    Promise.all([api.getProfile(env.target), api.getPolicy().catch(() => null), api.nativeDefaults().catch(() => null), api.suggestedModels().catch(() => ({}))])
      .then(([detail, pol, nat, sug]) => {
        if (cancelled) return;
        setSaved(detail.layer);
        setDraft(detail.layer);
        setPolicy(pol?.layer ?? null);
        setDefaults(nat);
        setModels(sug);
      })
      .catch((err) => !cancelled && setError(errorText(err)));
    return () => {
      cancelled = true;
    };
  }, [env.target, reload]);

  const pick = (l: Layer | null) => JSON.stringify({ o: l?.orchestrator ?? {}, d: l?.delegation ?? {} });
  const dirty = !!draft && pick(draft) !== pick(saved);
  useEffect(() => env.onDirty(dirty), [dirty, env]);
  useEffect(() => () => env.onDirty(false), [env]);

  const save = async (): Promise<boolean> => {
    if (!saved || !draft || !dirty) return false;
    setSaving(Date.now());
    setSaveError(null);
    try {
      // Solo cambian `[orchestrator]` y `[delegation]` sobre lo que se acaba de leer.
      await api.saveProfile(env.target, { ...saved, orchestrator: draft.orchestrator, delegation: draft.delegation });
      env.onDirty(false);
      setAnnounce("Guardado en Reins. Falta aplicar.");
      setReload((r) => r + 1);
      env.actions.changed();
      return true;
    } catch (err) {
      setSaveError(errorText(err));
      return false;
    } finally {
      setSaving(null);
    }
  };
  useSimpleHandle(env, () => void save());

  const ctx: EditorContext = { isPolicy, policy, defaults, models, agents: env.agents };
  const update = (f: (l: Layer) => Layer) => setDraft((d) => (d ? f(d) : d));
  const orch = new Map(env.status.effective.orchestrator);
  const forClient = (p: Provider) => env.filter === "both" || p === env.filter;
  const forAll = env.model.edges.filter((e) => e.from === "main" && e.kind === "base").map((e) => env.model.nodes[e.to]).filter((n): n is GraphNode => !!n && n.kind !== "instructions");
  const pendingApply = out.entries.some((e) => e.op && e.op !== "unchanged" && e.op !== "conflict");
  const menu: MenuItem[] = [
    { kind: "item", label: "Pedir un cambio al asistente", run: () => env.actions.ask(node) },
    ...(env.status.detections.some((d) => d.binary) ? [{ kind: "item", label: "Probar", run: () => env.actions.probe(node) } as MenuItem] : []),
    { kind: "item", label: "¿De dónde sale?", run: () => setOrigin((o) => !o) },
  ];

  const settings = !draft ? null : (
    <div className="lz-main-settings">
      <OrchestratorSection draft={draft} update={update} ctx={ctx} />
      <DelegationSection draft={draft} update={update} ctx={ctx} />
      <div className="lz-block">
        <h3>Piezas para todos</h3>
        {forAll.length === 0 ? (
          <p className="lz-hint" style={{ marginTop: 0 }}>Ninguna todavía.</p>
        ) : (
          <ul className="lz-list">
            {forAll.map((n) => (
              <li key={n.id}>
                <button type="button" onClick={() => env.actions.open(n.id, { kind: "parent", id: "main", label: "Agente principal" })}>
                  <span>{n.name}</span>
                  <span className="r">{n.marks[0]?.label ?? layerName(n)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );

  return (
    <>
      <PieceHead env={env} title="Agente principal" meta={`Orquestador · ${layerName(node)}`} titleRef={title} menu={menu} menuLabel="Más acciones del agente principal" />
      <div className="lz-piece-sum">
        <MarkNotes node={node} env={env} />
        <dl className="lz-kv">
          {node.clients.filter(forClient).map((p) => (
            <Row key={p} k={client[p]} v={modelText(orch.get(p)?.value.model, orch.get(p)?.value.effort)} />
          ))}
        </dl>
        {origin && <OriginBlock lines={originText(node, env.status)} />}
        <ProbeBlock node={node} env={env} />
      </div>
      <Tabs
        tabs={[
          { id: "settings", label: "Ajustes" },
          { id: "out", label: "Lo que se escribe" },
        ]}
        current={tab}
        onChange={setTab}
        idPrefix="pv"
        label="Secciones del agente principal"
      />
      <div className="lz-pb" id={`pv-${tab}`} role="tabpanel" aria-labelledby={`pv-tab-${tab}`}>
        {error ? (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">
              No se pudo leer el agente principal: {error}
              <div className="lz-actions">
                <button type="button" className="lz-link" onClick={() => setReload((r) => r + 1)}>
                  Reintentar
                </button>
              </div>
            </div>
          </div>
        ) : tab === "out" ? (
          <OutTab out={out} literal={() => false} onCompare={env.actions.compare} onBringDisk={() => undefined} />
        ) : draft ? (
          settings
        ) : (
          <p className="lz-hint" role="status">
            Leyendo el agente principal…
          </p>
        )}
      </div>
      {saveError && (
        <div className="lz-note err lz-pnote" role="alert">
          <Icon name="error" />
          <div className="grow">{saveError}</div>
        </div>
      )}
      {env.exit && dirty && (
        <ExitConfirm
          name="el agente principal"
          onKeep={env.onExitCancel}
          onDiscard={() => {
            const run = env.exit!;
            setDraft(saved);
            env.onDirty(false);
            run();
          }}
          onSave={async () => {
            const run = env.exit!;
            if (await save()) run();
          }}
        />
      )}
      {draft && (
        <div className="lz-pf">
          {dirty ? (
            <span className="state dirty">Cambios sin guardar</span>
          ) : pendingApply ? (
            <span className="state">
              Guardado en Reins · falta aplicar{" "}
              <button type="button" className="lz-link" onClick={env.actions.review}>
                Revisar y aplicar
              </button>
            </span>
          ) : (
            <span className="state">Al día en Reins</span>
          )}
          {dirty ? (
            <button type="button" className="lz-btn line" onClick={() => setDraft(saved)}>
              Descartar
            </button>
          ) : (
            <button type="button" className="lz-btn" onClick={() => env.actions.ask(node)}>
              Pedir un cambio
            </button>
          )}
          <button type="button" className="lz-btn primary" disabled={!dirty || saving !== null} aria-describedby={dirty ? undefined : "pv-main-reason"} onClick={() => void save()}>
            {saving !== null ? (
              <>
                Guardando…{Date.now() - saving > 2000 && <> <Elapsed start={saving} /> s</>}
              </>
            ) : (
              <>
                Guardar <kbd className="lz-kbd-in">⌘S</kbd>
              </>
            )}
          </button>
          <span id="pv-main-reason" className="lz-sr">
            Sin cambios
          </span>
        </div>
      )}
      <span className="lz-sr" role="status">
        {announce}
      </span>
    </>
  );
}

