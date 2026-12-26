// Modelo del lienzo: deriva nodos, aristas y marcadores de los datos reales del núcleo
// (`Status`, `Plan`, conflictos y, si la hay, una propuesta del asistente) y calcula la
// disposición automática y la geometría de las aristas.
//
// Es un módulo puro (sin React ni DOM) para poder razonarlo y probarlo aparte. Las reglas
// están en docs/spec/16-lienzo.md y en el shape (docs/design/proposals/2026-12-01-shape-lienzo.md,
// §3.1 y §4).

import type {
  Agent,
  Conflict,
  Hook,
  Layer,
  Mcp,
  Op,
  Origin,
  Provider,
  Skill,
  Status,
  VerifyReport,
} from "../types";
import { tr } from "../i18n";

export type NodeKind = "main" | "instructions" | "agent" | "mcp" | "group" | "skill" | "hook" | "foreign-hook" | "plugin";

/** Marcador de excepción de un nodo; un nodo muestra solo el de mayor prioridad. */
export type MarkKind = "error" | "drift" | "conflict" | "missing-env" | "not-loaded" | "quarantine";

export interface Mark {
  kind: MarkKind;
  /** Texto corto para el nodo. */
  label: string;
  /** Explicación para el Inspector. */
  detail: string;
}

/** Prioridad de los marcadores (shape §4): menor número gana. */
const MARK_PRIORITY: Record<MarkKind, number> = {
  error: 1,
  drift: 2,
  conflict: 3,
  "missing-env": 4,
  "not-loaded": 5,
  quarantine: 6,
};

export interface GraphNode {
  id: string;
  kind: NodeKind;
  name: string;
  /** Línea secundaria (modelo, tipo…); vacía si no aporta. */
  subline: string;
  /** Capa de origen; `null` para lo que no gestiona Reins o se compone de varias capas. */
  origin: Origin | null;
  /** Clientes donde se instala. */
  clients: Provider[];
  marks: Mark[];
  /** Pieza nueva o cambiada por la propuesta en discusión («Propuesta · Pn»). */
  proposal: string | null;
  /** Gana la política sobre un valor del perfil. */
  overridden: boolean;
  /** Lo instaló alguien fuera de Reins. */
  foreign: boolean;
  /** Grupo al que pertenece (skills o hooks). */
  parent: string | null;
  /** Hijos de un grupo, en orden. */
  children: string[];
  /** Datos de origen para el Inspector. */
  data: NodeData;
}

export type NodeData =
  | { kind: "main" }
  | { kind: "instructions" }
  | { kind: "agent"; agent: Agent }
  | { kind: "mcp"; mcp: Mcp }
  | { kind: "group"; of: "skills" | "hooks" }
  | { kind: "skill"; skill: Skill }
  | { kind: "hook"; hook: Hook }
  | { kind: "foreign-hook"; event: string; detail: string[] }
  | { kind: "plugin"; plugin: string; provider: Provider }
  /** Instalado en un cliente sin pasar por Reins (inventario con propietario externo). */
  | { kind: "external"; what: "agent" | "mcp" | "skill"; where: Partial<Record<Provider, string>> };

export interface GraphEdge {
  id: string;
  from: string;
  to: string;
  /** `delegate`: un subagente delega en otro; `use`: un subagente usa una pieza suya. */
  kind: "base" | "child" | "conflict" | "delegate" | "use";
  /** Frase de la relación, mostrada a demanda: [inicio, resto opcional]. */
  label?: [string, string?];
  conflict?: Conflict;
  /** El conflicto lo resuelve la propuesta en discusión. */
  resolved?: boolean;
}

export interface GraphModel {
  nodes: Record<string, GraphNode>;
  order: string[];
  edges: GraphEdge[];
  /** Conflictos que se muestran (actuales o, con propuesta, los que introduce y siguen). */
  conflicts: Conflict[];
  /** Conflictos que la propuesta resuelve. */
  resolved: Conflict[];
}

/** Lo que una propuesta del asistente añade o cambia, ya resuelto contra el perfil guardado. */
export interface ProposalOverlay {
  /** Capa propuesta (perfil completo). */
  layer: Layer;
  /** Capa guardada del mismo ámbito, para saber qué es nuevo o cambia. */
  saved: Layer | null;
  introduced: Conflict[];
  remaining: Conflict[];
  resolved: Conflict[];
}

/** Grupos con más hijos que esto se muestran como lista en el Inspector, no como nodos. */
export const MAX_CHILD_NODES = 8;

/** Tamaño de cada tipo de nodo (DESIGN.md, «Tamaños de nodo»). */
export function nodeSize(node: Pick<GraphNode, "kind" | "parent">): { w: number; h: number } {
  if (node.parent) return { w: 148, h: 44 };
  switch (node.kind) {
    case "main":
      // Alto para dos líneas secundarias: con «Ambos», un modelo por cliente.
      return { w: 248, h: 80 };
    case "instructions":
      return { w: 200, h: 52 };
    case "agent":
      return { w: 184, h: 56 };
    default:
      return { w: 168, h: 52 };
  }
}

const providerName: Record<Provider, string> = { claude: "Claude Code", codex: "Codex" };

/** Clientes donde se instala una pieza con esta lista de providers. */
function clientsOf(listed: Provider[] | undefined, targets: Provider[]): Provider[] {
  return !listed || listed.length === 0 ? targets : targets.filter((p) => listed.includes(p));
}

/** Nodo del lienzo al que corresponde una operación del plan, por su etiqueta. */
export function nodeForOp(op: Op): string | null {
  const label = op.label;
  const after = (prefix: string) => label.slice(prefix.length).split(" (")[0].trim();
  // La etiqueta viene del núcleo, en español o en inglés según su idioma.
  const agent = ["subagente ", "subagent "].find((prefix) => label.startsWith(prefix));
  if (label.startsWith("skill ")) return `skill:${after("skill ")}`;
  if (label.startsWith("MCP ")) return `mcp:${after("MCP ")}`;
  if (agent) return `agent:${after(agent)}`;
  if (label.startsWith("hook ")) return `hook:${after("hook ")}`;
  if (/instrucciones|instructions/.test(label)) return "instructions";
  if (/orquestador|orchestrator|delegación|delegation/.test(label)) return "main";
  return null;
}

/** Texto de un modelo y su esfuerzo para la línea secundaria. */
function modelText(model: string | null | undefined, effort: string | null | undefined): string {
  if (model && effort) return `${model} · ${effort}`;
  return model ?? (effort ? tr(`esfuerzo ${effort}`, `effort ${effort}`) : tr("hereda", "inherits"));
}

/** Las piezas de una capa por tipo y nombre, para comparar guardado y propuesto. */
function itemsByName(layer: Layer | null) {
  return {
    agents: new Map((layer?.agents ?? []).map((a) => [a.name, a])),
    mcp: new Map((layer?.mcp ?? []).map((m) => [m.name, m])),
    skills: new Map((layer?.skills ?? []).map((s) => [s.name, s])),
    hooks: new Map((layer?.hooks ?? []).map((h) => [h.name, h])),
  };
}

const same = (a: unknown, b: unknown) => JSON.stringify(comparable(a)) === JSON.stringify(comparable(b));

/** Un agente con archivo nativo se instala desde ese archivo: su descripción en la capa no
 * cuenta como cambio (el núcleo ya muestra la del archivo; la propuesta puede traer la copia). */
function comparable(item: unknown): unknown {
  const agent = item as Agent | undefined;
  if (agent && typeof agent === "object" && "files" in agent && agent.files && Object.keys(agent.files).length) {
    return { ...agent, description: undefined };
  }
  return item;
}

/**
 * Construye el modelo del lienzo.
 *
 * - `scope = "policy"` muestra solo lo que viene de la política (lo demás queda fantasma en la
 *   interfaz; aquí se marca con `origin`).
 * - `verify` son los resultados de «Probar» por cliente: las piezas que el cliente no ve se
 *   marcan «No cargado».
 * - `client` es el filtro de cliente: el agente principal enseña solo su modelo y los grupos
 *   cuentan solo sus piezas para ese cliente (spec 16, «Filtro»).
 */
export function buildModel(
  status: Status,
  plan: { ops: Op[] } | null,
  proposal: ProposalOverlay | null,
  verify: Partial<Record<Provider, VerifyReport>>,
  client: Provider | "both" = "both",
): GraphModel {
  const eff = status.effective;
  const targets = status.providers.length > 0 ? status.providers : (["claude", "codex"] as Provider[]);
  const nodes: Record<string, GraphNode> = {};
  const order: string[] = [];
  const add = (node: Omit<GraphNode, "marks" | "proposal" | "overridden" | "foreign" | "parent" | "children"> & Partial<GraphNode>) => {
    nodes[node.id] = {
      marks: [],
      proposal: null,
      overridden: false,
      foreign: false,
      parent: null,
      children: [],
      ...node,
    } as GraphNode;
    order.push(node.id);
    return nodes[node.id];
  };

  // Agente principal.
  const orch = new Map(eff.orchestrator);
  const delegation = eff.delegation_enabled?.value;
  const modelOf = (p: Provider) => {
    const choice = orch.get(p)?.value;
    return choice ? modelText(choice.model, choice.effort) : tr("el del cliente", "the client's");
  };
  // Con un cliente elegido, solo su modelo; con «Ambos», uno por línea y con su cliente.
  const mainLine =
    delegation === false
      ? tr("Sin delegación", "No delegation")
      : client !== "both"
        ? modelOf(client)
        : targets.length === 1
          ? modelOf(targets[0])
          : targets.map((p) => `${providerName[p]} · ${modelOf(p)}`).join("\n");
  const mainOrigin = eff.orchestrator.some(([, s]) => s.origin === "corporate")
    ? eff.orchestrator.every(([, s]) => s.origin === "corporate")
      ? "corporate"
      : null
    : eff.orchestrator.length > 0
      ? "personal"
      : null;
  add({ id: "main", kind: "main", name: tr("Agente principal", "Main agent"), subline: mainLine, origin: mainOrigin, clients: targets, data: { kind: "main" } });

  if (eff.instructions.length > 0 || eff.instructions_files.length > 0) {
    const origins = new Set([...eff.instructions, ...eff.instructions_files].map((s) => s.origin));
    add({
      id: "instructions",
      kind: "instructions",
      name: tr("Instrucciones", "Instructions"),
      subline: "",
      origin: origins.size === 1 ? [...origins][0] : null,
      clients: targets,
      data: { kind: "instructions" },
    });
  }

  for (const { value: agent, origin } of eff.agents) {
    const clients = clientsOf(agent.providers, targets);
    if (delegation === false) continue;
    const subline = clients.length === 1 && targets.length > 1 ? tr(`Subagente · solo ${providerName[clients[0]]}`, `Subagent · only ${providerName[clients[0]]}`) : tr("Subagente", "Subagent");
    add({ id: `agent:${agent.name}`, kind: "agent", name: agent.name, subline, origin, clients, data: { kind: "agent", agent } });
  }

  for (const { value: mcp, origin } of eff.mcp) {
    add({
      id: `mcp:${mcp.name}`,
      kind: "mcp",
      name: mcp.name,
      subline: mcp.enabled === false ? tr("Desactivado", "Off") : `MCP · ${mcp.type}`,
      origin,
      clients: clientsOf(mcp.providers, targets),
      data: { kind: "mcp", mcp },
    });
  }

  if (eff.skills.length > 0) {
    const group = add({ id: "skills", kind: "group", name: `Skills · ${eff.skills.length}`, subline: "", origin: null, clients: targets, data: { kind: "group", of: "skills" } });
    for (const { value: skill, origin } of eff.skills) {
      const id = `skill:${skill.name}`;
      add({ id, kind: "skill", name: skill.name, subline: "", origin, clients: clientsOf(skill.providers, targets), parent: "skills", data: { kind: "skill", skill } });
      group.children.push(id);
    }
  }

  const hasHooks = eff.hooks.length > 0;
  if (hasHooks) {
    const group = add({ id: "hooks", kind: "group", name: `Hooks · ${eff.hooks.length}`, subline: "", origin: null, clients: targets, data: { kind: "group", of: "hooks" } });
    for (const { value: hook, origin } of eff.hooks) {
      const id = `hook:${hook.name}`;
      add({ id, kind: "hook", name: hook.name, subline: hook.event, origin, clients: clientsOf(hook.providers, targets), parent: "hooks", data: { kind: "hook", hook } });
      group.children.push(id);
    }
  }

  // Plugins detectados en el inventario (no los gestiona Reins).
  for (const inv of status.inventories) {
    for (const plugin of inv.plugins) {
      const id = `plugin:${plugin}`;
      if (nodes[id]) {
        nodes[id].clients = [...new Set([...nodes[id].clients, inv.provider])];
        continue;
      }
      add({ id, kind: "plugin", name: plugin.split("@")[0], subline: tr("No gestionado", "Not managed"), origin: null, clients: [inv.provider], foreign: true, data: { kind: "plugin", plugin, provider: inv.provider } });
    }
  }

  // Piezas instaladas fuera de Reins en cada cliente (spec 16): forman parte de lo que recibe
  // el agente aunque Reins no las gestione.
  const ensureSkills = () =>
    nodes.skills ?? add({ id: "skills", kind: "group", name: "Skills", subline: "", origin: null, clients: targets, data: { kind: "group", of: "skills" } });
  for (const inv of status.inventories) {
    const sets = [
      ["agent", inv.agents],
      ["mcp", inv.mcp],
      ["skill", inv.skills],
    ] as const;
    for (const [what, items] of sets) {
      for (const item of items) {
        if (item.owner !== "external") continue;
        const id = `${what}:${item.name}`;
        const existing = nodes[id];
        if (existing) {
          // Ya está (gestionada en otro cliente o vista en el otro inventario): se suma el cliente.
          if (existing.data.kind === "external") {
            existing.clients = [...new Set([...existing.clients, inv.provider])];
            existing.data.where[inv.provider] = item.path;
          }
          continue;
        }
        const parent = what === "skill" ? ensureSkills() : null;
        add({
          id,
          kind: what,
          name: item.name,
          subline: tr("Fuera de Reins", "Outside Reins"),
          origin: null,
          clients: [inv.provider],
          foreign: true,
          parent: parent?.id ?? null,
          data: { kind: "external", what, where: { [inv.provider]: item.path } },
        });
        parent?.children.push(id);
      }
    }
  }
  // Eventos con hooks que Reins no gestiona en ese cliente.
  for (const inv of status.inventories) {
    const managed = new Set(eff.hooks.filter((h) => clientsOf(h.value.providers, targets).includes(inv.provider)).map((h) => h.value.event));
    for (const event of inv.hooks) {
      if (managed.has(event)) continue;
      const id = `foreign-hook:${event}`;
      if (nodes[id]) {
        nodes[id].clients = [...new Set([...nodes[id].clients, inv.provider])];
        continue;
      }
      const group = nodes.hooks ?? add({ id: "hooks", kind: "group", name: "Hooks", subline: "", origin: null, clients: targets, data: { kind: "group", of: "hooks" } });
      add({ id, kind: "foreign-hook", name: event, subline: tr("Fuera de Reins", "Outside Reins"), origin: null, clients: [inv.provider], foreign: true, parent: "hooks", data: { kind: "foreign-hook", event, detail: [] } });
      group.children.push(id);
    }
  }

  // Propuesta: piezas nuevas o cambiadas respecto al perfil guardado.
  let pn = 0;
  const mark = (_id: string) => `P${++pn}`;
  if (proposal) {
    const before = itemsByName(proposal.saved);
    const after = itemsByName(proposal.layer);
    const ensureGroup = (of: "skills" | "hooks") => {
      if (!nodes[of]) add({ id: of, kind: "group", name: of === "skills" ? "Skills · 0" : "Hooks · 0", subline: "", origin: null, clients: targets, data: { kind: "group", of } });
      return nodes[of];
    };
    for (const [name, agent] of after.agents) {
      const id = `agent:${name}`;
      if (same(before.agents.get(name), agent)) continue;
      if (!nodes[id]) add({ id, kind: "agent", name, subline: tr("Subagente", "Subagent"), origin: "personal", clients: clientsOf(agent.providers, targets), data: { kind: "agent", agent } });
      nodes[id].proposal = mark(id);
    }
    for (const [name, mcp] of after.mcp) {
      const id = `mcp:${name}`;
      if (same(before.mcp.get(name), mcp)) continue;
      if (!nodes[id]) add({ id, kind: "mcp", name, subline: `MCP · ${mcp.type}`, origin: "personal", clients: clientsOf(mcp.providers, targets), data: { kind: "mcp", mcp } });
      nodes[id].proposal = mark(id);
    }
    for (const [name, skill] of after.skills) {
      const id = `skill:${name}`;
      if (same(before.skills.get(name), skill)) continue;
      const group = ensureGroup("skills");
      if (!nodes[id]) {
        add({ id, kind: "skill", name, subline: "", origin: "personal", clients: clientsOf(skill.providers, targets), parent: "skills", data: { kind: "skill", skill } });
        group.children.push(id);
        group.name = `Skills · ${group.children.length}`;
      }
      nodes[id].proposal = mark(id);
    }
    for (const [name, hook] of after.hooks) {
      const id = `hook:${name}`;
      if (same(before.hooks.get(name), hook)) continue;
      const group = ensureGroup("hooks");
      if (!nodes[id]) {
        add({ id, kind: "hook", name, subline: hook.event, origin: "personal", clients: clientsOf(hook.providers, targets), parent: "hooks", data: { kind: "hook", hook } });
        group.children.push(id);
      } else {
        nodes[id].clients = clientsOf(hook.providers, targets);
      }
      nodes[id].proposal = mark(id);
    }
    // Lo que la propuesta quita se marca, sin borrarlo del lienzo hasta aplicar.
    for (const [kind, prefix] of [["agents", "agent"], ["mcp", "mcp"], ["skills", "skill"], ["hooks", "hook"]] as const) {
      for (const name of before[kind].keys()) {
        if (!after[kind].has(name) && nodes[`${prefix}:${name}`]) nodes[`${prefix}:${name}`].proposal = tr(`${mark(name)} · Se quita`, `${mark(name)} · Removed`);
      }
    }
  }

  // Conflictos: con propuesta, los que introduce y los que siguen; sin ella, los actuales.
  const conflicts = proposal ? [...proposal.introduced, ...proposal.remaining] : status.conflicts;
  const resolved = proposal ? proposal.resolved : [];
  // Los hooks ajenos que comparten evento con uno de Reins también se ven, sin aviso.
  const companions = new Map<string, { subjects: string[]; providers: Provider[]; detail: string[] }>();
  for (const c of status.hook_companions ?? []) {
    const known = companions.get(c.subjects[1]) ?? { subjects: [c.subjects[1]], providers: [], detail: [] };
    known.providers = [...new Set([...known.providers, c.provider])];
    known.detail = [...new Set([...known.detail, ...c.commands])];
    companions.set(c.subjects[1], known);
  }
  for (const c of [...companions.values(), ...conflicts, ...resolved]) {
    for (const subject of c.subjects) {
      if (!subject.startsWith("foreign-hook:")) continue;
      const existing = nodes[subject];
      if (existing?.data.kind === "foreign-hook") {
        if (existing.data.detail.length === 0) existing.data.detail = c.detail;
        continue;
      }
      if (!existing) {
        const event = subject.slice("foreign-hook:".length);
        const group = nodes.hooks;
        add({ id: subject, kind: "foreign-hook", name: event, subline: tr("Fuera de Reins", "Outside Reins"), origin: null, clients: c.providers, foreign: true, parent: group ? "hooks" : null, data: { kind: "foreign-hook", event, detail: c.detail } });
        group?.children.push(subject);
      }
    }
  }
  // Los grupos cuentan sus piezas para el cliente elegido (todas con «Ambos»).
  for (const g of ["skills", "hooks"] as const) {
    const group = nodes[g];
    if (!group) continue;
    const count = group.children.filter((c) => client === "both" || nodes[c]?.clients.includes(client)).length;
    group.name = `${g === "skills" ? "Skills" : "Hooks"} · ${count}`;
  }
  for (const c of conflicts) {
    for (const subject of c.subjects) {
      nodes[subject]?.marks.push({ kind: "conflict", label: tr("Conflicto", "Conflict"), detail: `${c.message} ${c.hint}` });
    }
  }

  // Valores que gana la política.
  for (const o of eff.overrides) {
    const [kind, name] = o.subject.split(".");
    const id = kind === "orchestrator" || kind === "delegation" ? "main" : kind === "agents" ? `agent:${name}` : kind === "skills" ? `skill:${name}` : kind === "mcp" ? `mcp:${name}` : kind === "hooks" ? `hook:${name}` : null;
    if (id && nodes[id]) nodes[id].overridden = true;
  }

  // Errores de validación por pieza.
  for (const f of status.findings.filter((f) => f.level === "error")) {
    const [kind, name] = f.subject.split(".");
    const id = kind === "agents" ? `agent:${name}` : kind === "skills" ? `skill:${name}` : kind === "mcp" ? `mcp:${name}` : kind === "hooks" ? `hook:${name}` : kind === "delegation" || kind === "orchestrator" ? "main" : null;
    if (id && nodes[id]) nodes[id].marks.push({ kind: "error", label: "Error", detail: f.message });
  }

  // Deriva: archivos nativos que cambiaron fuera de Reins.
  for (const op of plan?.ops ?? []) {
    if (op.op !== "conflict") continue;
    const id = nodeForOp(op);
    if (id && nodes[id]) nodes[id].marks.push({ kind: "drift", label: op.cause === "unmanaged" ? tr("Ya existe fuera de Reins", "Exists outside Reins") : op.cause === "other_manager" ? tr("Lo gestiona otra herramienta", "Managed by another tool") : tr("Cambió fuera de Reins", "Changed outside Reins"), detail: op.reason ?? op.path });
  }

  // Variables que faltan, en las piezas que las usan.
  for (const name of status.env.missing) {
    for (const { value: mcp } of eff.mcp) {
      const vars = [mcp.bearer_env, ...(mcp.env_vars ?? []), ...Object.values(mcp.header_env ?? {})];
      if (vars.includes(name) && nodes[`mcp:${mcp.name}`]) {
        nodes[`mcp:${mcp.name}`].marks.push({ kind: "missing-env", label: tr("Falta una variable", "A variable is missing"), detail: tr(`La variable ${name} no está definida ni en el almacén de Reins ni en tu entorno.`, `The variable ${name} is not defined in Reins' store or in your environment.`) });
      }
    }
  }

  // «Probar»: lo que el cliente no ve.
  for (const [provider, report] of Object.entries(verify) as [Provider, VerifyReport][]) {
    for (const item of report.items.filter((i) => i.outcome === "missing")) {
      const id = item.kind === "agent" ? `agent:${item.name}` : item.kind === "skill" ? `skill:${item.name}` : `mcp:${item.name}`;
      nodes[id]?.marks.push({ kind: "not-loaded", label: tr("No cargado", "Not loaded"), detail: tr(`${providerName[provider]} no lo ve.${item.detail ? ` ${item.detail}` : ""}`, `${providerName[provider]} does not see it.${item.detail ? ` ${item.detail}` : ""}`) });
    }
  }

  for (const node of Object.values(nodes)) node.marks.sort((a, b) => MARK_PRIORITY[a.kind] - MARK_PRIORITY[b.kind]);
  // Un grupo plegado enseña el marcador más grave de sus piezas (los conflictos ya existentes
  // se marcan desde la entrada, decisión del usuario del 2026-12-01).
  for (const node of Object.values(nodes)) {
    if (node.kind !== "group") continue;
    const child = node.children.map((c) => nodes[c]).filter((c) => c && c.marks.length > 0).sort((a, b) => MARK_PRIORITY[a.marks[0].kind] - MARK_PRIORITY[b.marks[0].kind])[0];
    if (child) node.marks.push({ ...child.marks[0], detail: `${child.name}: ${child.marks[0].detail}` });
  }

  const edges = buildEdges(nodes, order, conflicts, resolved);
  return { nodes, order, edges, conflicts, resolved };
}

/** Si un grupo muestra sus hijos como nodos o como lista en el Inspector. */
export function childrenAsNodes(group: GraphNode): boolean {
  return group.children.length > 0 && group.children.length <= MAX_CHILD_NODES;
}

/** Nodo visible que representa a `id`: él mismo o su grupo si los hijos no se dibujan. */
export function visibleFor(model: GraphModel, id: string, expanded: Set<string>): string | null {
  const node = model.nodes[id];
  if (!node) return null;
  if (!node.parent) return id;
  const group = model.nodes[node.parent];
  return group && expanded.has(group.id) && childrenAsNodes(group) ? id : node.parent;
}

/** Nombres de los otros hooks que se ejecutan en el mismo evento que `node`. */
export function hookCompanions(status: Status, node: GraphNode): string[] {
  const names = (status.hook_companions ?? []).filter((c) => c.subjects.includes(node.id)).map((c) => {
    const other = c.subjects[0] === node.id ? c.subjects[1] : c.subjects[0];
    return other.startsWith("foreign-hook:") ? tr("hooks de fuera de Reins", "hooks from outside Reins") : other.slice("hook:".length);
  });
  return [...new Set(names)];
}

function buildEdges(nodes: Record<string, GraphNode>, order: string[], conflicts: Conflict[], resolved: Conflict[]): GraphEdge[] {
  const edges: GraphEdge[] = [];
  for (const id of order) {
    const n = nodes[id];
    if (id === "main" || n.parent) continue;
    let label: [string, string?] | undefined;
    switch (n.kind) {
      case "instructions":
        label = [tr("Lo lee al empezar", "Reads it at the start")];
        break;
      case "agent":
        label = n.data.kind === "agent" ? [tr("Delega cuando…", "Delegates when…"), n.data.agent.description] : undefined;
        break;
      case "mcp":
        label = [tr("Puede usar sus herramientas", "Can use its tools")];
        break;
      case "group":
        label = n.data.kind === "group" && n.data.of === "skills" ? [tr("Las carga cuando encajan con su descripción", "Loads them when they match their description")] : [tr("Se ejecutan en eventos del cliente", "They run on client events")];
        break;
      case "plugin":
        label = [tr("Plugin instalado fuera de Reins", "Plugin installed outside Reins")];
        break;
    }
    // Un MCP exclusivo de un subagente cuelga de ese subagente, no del agente principal.
    if (n.kind === "mcp" && n.data.kind === "mcp" && n.data.mcp.exclusive) continue;
    edges.push({ id: `e:${id}`, from: "main", to: id, kind: "base", label });
  }
  // Conexiones propias de cada subagente (spec 19): delegación y piezas que usa.
  for (const id of order) {
    const n = nodes[id];
    if (n.kind !== "agent" || n.data.kind !== "agent") continue;
    const agent = n.data.agent;
    for (const target of agent.delegates ?? []) {
      if (nodes[`agent:${target}`]) edges.push({ id: `d:${id}>${target}`, from: id, to: `agent:${target}`, kind: "delegate", label: [tr("Delega en", "Delegates to"), target] });
    }
    for (const name of agent.mcp ?? []) {
      if (nodes[`mcp:${name}`]) edges.push({ id: `u:${id}>mcp:${name}`, from: id, to: `mcp:${name}`, kind: "use", label: [tr("Usa sus herramientas", "Uses its tools")] });
    }
  }
  for (const id of order) {
    const n = nodes[id];
    if (n.kind !== "group") continue;
    for (const child of n.children) edges.push({ id: `k:${child}`, from: id, to: child, kind: "child" });
  }
  const conflictEdges = (list: Conflict[], isResolved: boolean) =>
    list
      .filter((c) => c.subjects.length >= 2)
      .forEach((c, i) => {
        edges.push({ id: `c:${isResolved ? "r" : "a"}${i}:${c.subjects.join("|")}`, from: c.subjects[0], to: c.subjects[1], kind: "conflict", conflict: c, resolved: isResolved });
      });
  conflictEdges(conflicts, false);
  conflictEdges(resolved, true);
  return edges;
}

// ---------------------------------------------------------------- disposición

export type Positions = Record<string, { x: number; y: number }>;

/** Ajuste a la rejilla de 8 px. */
export const snap = (v: number) => Math.round(v / 8) * 8;

/**
 * Disposición automática por filas y columnas (determinista, sin motor de diseño): fila de
 * instrucciones arriba, agente principal en el centro, subagentes debajo (5 por fila), MCP a la
 * izquierda, grupos y plugins a la derecha; los hijos de un grupo desplegado a su derecha.
 */
export function autoLayout(model: GraphModel, expanded: Set<string>): Positions {
  const pos: Positions = {};
  const top = model.order.filter((id) => !model.nodes[id].parent);
  pos.main = { x: 0, y: 0 };
  if (model.nodes.instructions) pos.instructions = { x: 0, y: -150 };
  const agents = top.filter((id) => model.nodes[id].kind === "agent");
  agents.forEach((id, i) => {
    const row = Math.floor(i / 5);
    const inRow = Math.min(5, agents.length - row * 5);
    const col = i % 5;
    pos[id] = { x: (col - (inRow - 1) / 2) * 232, y: 170 + row * 110 };
  });
  // Las columnas laterales se apartan lo necesario para no pisar la fila de subagentes más
  // ancha (con 3 subagentes, el primero llega a x = -324 y chocaba con la columna de MCP).
  const rowHalf = agents.length > 0 ? ((Math.min(5, agents.length) - 1) / 2) * 232 + nodeSize({ kind: "agent", parent: null }).w / 2 : 0;
  const side = Math.max(380, rowHalf + 48 + nodeSize({ kind: "mcp", parent: null }).w / 2);
  // La columna de MCP se centra en el agente principal, pero si baja hasta la fila de
  // subagentes sube lo necesario: arriba a la izquierda no hay nada y así sus aristas no
  // cruzan a los subagentes.
  const mcps = top.filter((id) => model.nodes[id].kind === "mcp");
  const mcpTop = -((mcps.length - 1) * 90) / 2;
  const mcpBottom = mcpTop + (mcps.length - 1) * 90 + nodeSize({ kind: "mcp", parent: null }).h / 2;
  const lift = agents.length > 0 && mcpBottom > 110 ? mcpBottom - 110 : 0;
  mcps.forEach((id, i) => {
    pos[id] = { x: -side, y: mcpTop - lift + i * 90 };
  });
  // Columna derecha: cada grupo ocupa la altura de sus hijos cuando está desplegado, para que
  // dos grupos abiertos (Skills y Hooks) no se monten uno sobre otro.
  const right = top.filter((id) => ["group", "plugin"].includes(model.nodes[id].kind));
  const open = (id: string) => model.nodes[id].kind === "group" && expanded.has(id) && childrenAsNodes(model.nodes[id]);
  const blockOf = (id: string) => Math.max(90, open(id) ? model.nodes[id].children.length * 56 + 34 : 90);
  const total = right.reduce((sum, id) => sum + blockOf(id), 0);
  let cursor = -total / 2;
  for (const id of right) {
    const block = blockOf(id);
    pos[id] = { x: side, y: cursor + block / 2 };
    cursor += block;
    const kids = model.nodes[id].children;
    kids.forEach((child, i) => {
      // Los hijos que no se dibujan toman la posición del grupo (para las aristas de conflicto).
      pos[child] = open(id) ? { x: side + 210, y: pos[id].y - ((kids.length - 1) * 56) / 2 + i * 56 } : { ...pos[id] };
    });
  }
  return pos;
}

// ---------------------------------------------------------------- geometría

export interface Box {
  l: number;
  t: number;
  r: number;
  b: number;
}

function anchor(node: GraphNode, p: { x: number; y: number }, side: "t" | "b" | "l" | "r") {
  const { w, h } = nodeSize(node);
  return side === "t" ? { x: p.x, y: p.y - h / 2 } : side === "b" ? { x: p.x, y: p.y + h / 2 } : side === "l" ? { x: p.x - w / 2, y: p.y } : { x: p.x + w / 2, y: p.y };
}

const bez = (a: { x: number; y: number }, c1: { x: number; y: number }, c2: { x: number; y: number }, b: { x: number; y: number }, t: number) => {
  const u = 1 - t;
  return {
    x: u * u * u * a.x + 3 * u * u * t * c1.x + 3 * u * t * t * c2.x + t * t * t * b.x,
    y: u * u * u * a.y + 3 * u * u * t * c1.y + 3 * u * t * t * c2.y + t * t * t * b.y,
  };
};

/** Trazado Bézier de una arista y el punto donde va su etiqueta. */
export function edgeGeometry(
  edge: GraphEdge,
  from: GraphNode,
  to: GraphNode,
  pf: { x: number; y: number },
  pt: { x: number; y: number },
  obstacles: Box[] = [],
) {
  let a, b, c1, c2;
  if (edge.kind === "child") {
    a = anchor(from, pf, "r");
    b = anchor(to, pt, "l");
    const k = Math.max(16, (b.x - a.x) / 2);
    c1 = { x: a.x + k, y: a.y };
    c2 = { x: b.x - k, y: b.y };
  } else if (edge.kind === "conflict" && Math.abs(pf.x - pt.x) < 40) {
    // Dos piezas apiladas (por ejemplo, dos hooks): corchete corto por la derecha.
    a = anchor(from, pf, "r");
    b = anchor(to, pt, "r");
    const d = `M${a.x} ${a.y} C${a.x + 16} ${a.y} ${b.x + 16} ${b.y} ${b.x} ${b.y}`;
    return { d, lx: a.x + 22, ly: (a.y + b.y) / 2, left: true, at: undefined };
  } else {
    const dx = pt.x - pf.x;
    const dy = pt.y - pf.y;
    const curve = (vertical: boolean) => {
      if (vertical) {
        const s = anchor(from, pf, dy > 0 ? "b" : "t");
        const e = anchor(to, pt, dy > 0 ? "t" : "b");
        const k = Math.max(20, Math.abs(e.y - s.y) / 2) * Math.sign(dy || 1);
        return { a: s, b: e, c1: { x: s.x, y: s.y + k }, c2: { x: e.x, y: e.y - k } };
      }
      const s = anchor(from, pf, dx > 0 ? "r" : "l");
      const e = anchor(to, pt, dx > 0 ? "l" : "r");
      const k = Math.max(20, Math.abs(e.x - s.x) / 2) * Math.sign(dx || 1);
      return { a: s, b: e, c1: { x: s.x + k, y: s.y }, c2: { x: e.x - k, y: e.y } };
    };
    // Las de conflicto salen por los lados si las piezas están separadas en horizontal: así no
    // atraviesan a los vecinos de su columna (como C1 en la maqueta aprobada). Las demás salen
    // por arriba o por abajo solo si la pieza está claramente encima o debajo (subagentes,
    // instrucciones); las columnas laterales se unen por los lados. Si la salida elegida cruza
    // otra pieza, se prueba la otra: una arista que pasa por detrás de un nodo parece unirlo.
    const preferVertical = edge.kind === "conflict" ? Math.abs(dx) < 120 : Math.abs(dy) * 1.5 >= Math.abs(dx);
    let chosen = curve(preferVertical);
    if (obstacles.length) {
      const others = obstacles.filter((o) => !inside(o, pf) && !inside(o, pt));
      const crosses = (c: ReturnType<typeof curve>) =>
        [0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85].some((t) => others.some((o) => inside(o, bez(c.a, c.c1, c.c2, c.b, t))));
      if (crosses(chosen)) {
        const alternative = curve(!preferVertical);
        if (!crosses(alternative)) chosen = alternative;
      }
    }
    ({ a, b, c1, c2 } = chosen);
  }
  const m = bez(a, c1, c2, b, 0.5);
  const start = a;
  const end = b;
  const k1 = c1;
  const k2 = c2;
  return { d: `M${a.x} ${a.y} C${c1.x} ${c1.y} ${c2.x} ${c2.y} ${b.x} ${b.y}`, lx: m.x, ly: m.y, left: false, at: (t: number) => bez(start, k1, k2, end, t) };
}

const inside = (o: Box, p: { x: number; y: number }) => p.x > o.l && p.x < o.r && p.y > o.t && p.y < o.b;

/**
 * Punto de la arista donde poner una etiqueta de `w × h` sin tapar ningún nodo: prueba varios
 * puntos de la curva desde el centro hacia fuera y devuelve el primero libre (o el centro).
 */
export function labelSpot(
  geometry: { lx: number; ly: number; at?: (t: number) => { x: number; y: number } },
  obstacles: Box[],
  w: number,
  h: number,
): { x: number; y: number } {
  if (!geometry.at) return { x: geometry.lx, y: geometry.ly };
  for (const t of [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.2, 0.8]) {
    const p = geometry.at(t);
    const box = { l: p.x - w / 2, t: p.y - h / 2, r: p.x + w / 2, b: p.y + h / 2 };
    if (!obstacles.some((o) => box.l < o.r && box.r > o.l && box.t < o.b && box.b > o.t)) return p;
  }
  return { x: geometry.lx, y: geometry.ly };
}

/** Caja que envuelve a los nodos `ids`. */
export function boundingBox(model: GraphModel, pos: Positions, ids: string[]): Box {
  let l = Infinity;
  let t = Infinity;
  let r = -Infinity;
  let b = -Infinity;
  for (const id of ids) {
    const node = model.nodes[id];
    const p = pos[id];
    if (!node || !p) continue;
    const { w, h } = nodeSize(node);
    l = Math.min(l, p.x - w / 2);
    t = Math.min(t, p.y - h / 2);
    r = Math.max(r, p.x + w / 2);
    b = Math.max(b, p.y + h / 2);
  }
  return Number.isFinite(l) ? { l, t, r, b } : { l: -100, t: -50, r: 100, b: 50 };
}

/** Nombre accesible de un nodo: nombre, tipo, excepciones y si se instala en el filtro. */
export function ariaLabel(node: GraphNode, dimmedOut: boolean): string {
  const kind: Record<NodeKind, string> = {
    main: tr("agente principal", "main agent"),
    instructions: tr("instrucciones", "instructions"),
    agent: tr("subagente", "subagent"),
    mcp: tr("servidor MCP", "MCP server"),
    group: tr("grupo", "group"),
    skill: "skill",
    hook: "hook",
    "foreign-hook": tr("evento con hooks fuera de Reins", "event with hooks outside Reins"),
    plugin: tr("plugin no gestionado", "unmanaged plugin"),
  };
  const parts = [node.name, kind[node.kind]];
  if (node.data.kind === "external") parts.push(tr("fuera de Reins", "outside Reins"));
  if (node.marks[0]) parts.push(node.marks[0].label);
  if (node.proposal) parts.push(tr(`propuesta ${node.proposal}`, `proposal ${node.proposal}`));
  if (node.overridden) parts.push(tr("gana la política", "the policy wins"));
  if (dimmedOut) parts.push(tr("no se instala en este cliente", "not installed in this client"));
  return parts.join(", ");
}
