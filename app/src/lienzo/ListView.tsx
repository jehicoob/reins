// Vista de lista: la misma estructura del lienzo como árbol accesible (`role="tree"`), con las
// relaciones en texto y los mismos estados de excepción (shape §6, alternativa equivalente).

import { useEffect, useRef, useState } from "react";
import type { KeyboardEvent, ReactElement as JSX } from "react";
import { Icon, MARK_ICON } from "./Icon";
import type { GraphModel, GraphNode } from "./graph";
import type { Provider } from "../types";
import { tr } from "../i18n";

const clientName: Record<Provider, string> = { claude: "Claude Code", codex: "Codex" };

interface Props {
  model: GraphModel;
  scope: "profile" | "policy";
  /** Filtro de cliente: lo que no recibe ese cliente se marca y se atenúa, como en el lienzo. */
  filter: Provider | "both";
  onInspect: (id: string) => void;
  onKey: (e: KeyboardEvent) => void;
}

const RELATION: Record<string, string> = {
  instructions: tr("Lo lee al empezar", "Reads it at the start"),
  agent: tr("Delega en él", "Delegates to it"),
  mcp: tr("Puede usar sus herramientas", "Can use its tools"),
  group: tr("Grupo", "Group"),
  plugin: tr("Plugin no gestionado", "Unmanaged plugin"),
  skill: "Skill",
  hook: "Hook",
  "foreign-hook": tr("Hooks en este evento", "Hooks on this event"),
};

export function ListView({ model, scope, filter, onInspect, onKey }: Props) {
  const [open, setOpen] = useState<Set<string>>(() => new Set(["main", ...model.order.filter((id) => model.nodes[id].kind === "group")]));
  const [focus, setFocus] = useState("main");
  const items = useRef(new Map<string, HTMLLIElement>());
  const visible = (n: GraphNode) => scope !== "policy" || n.kind === "main" || n.kind === "group" || n.origin === "corporate";
  const top = model.order.filter((id) => !model.nodes[id].parent && id !== "main" && visible(model.nodes[id]));

  // Orden lineal de los elementos visibles, para las flechas.
  const flat = ["main", ...top.flatMap((id) => [id, ...(open.has(id) ? model.nodes[id].children.filter((c) => visible(model.nodes[c])) : [])])];

  useEffect(() => {
    items.current.get("main")?.focus({ preventScroll: true });
  }, []);

  const move = (id: string) => {
    setFocus(id);
    items.current.get(id)?.focus();
  };

  const onKeyDown = (id: string, e: KeyboardEvent<HTMLLIElement>) => {
    e.stopPropagation();
    const i = flat.indexOf(id);
    const node = model.nodes[id];
    if (e.key === "ArrowDown" && i < flat.length - 1) move(flat[i + 1]);
    else if (e.key === "ArrowUp" && i > 0) move(flat[i - 1]);
    else if (e.key === "ArrowRight" && node.kind === "group") setOpen((s) => new Set(s).add(id));
    else if (e.key === "ArrowLeft" && node.kind === "group") setOpen((s) => { const n = new Set(s); n.delete(id); return n; });
    else if (e.key === "ArrowLeft" && node.parent) move(node.parent);
    else if (e.key === "Enter" || e.key === " ") onInspect(id);
    else {
      onKey(e);
      return;
    }
    e.preventDefault();
  };

  const row = (n: GraphNode, relation: string) => {
    const mark = n.marks[0];
    const out = filter !== "both" && !n.clients.includes(filter);
    return (
      <span className={out ? "ti out" : "ti"} onClick={() => onInspect(n.id)}>
        <b>{n.name}</b>
        <span className="rel">{n.foreign && n.kind !== "plugin" ? tr(`${relation} · Fuera de Reins`, `${relation} · Outside Reins`) : relation}</span>
        {out && <span className="rel">{tr("No se instala en ", "Not installed in ")}{clientName[filter as Provider]}</span>}
        {mark && (
          <span className="ex">
            <Icon name={MARK_ICON[mark.kind]} />
            {mark.label}
          </span>
        )}
        {n.proposal && <span className="rel">{tr("Propuesta · ", "Proposal · ")}{n.proposal}</span>}
        {n.overridden && <span className="rel">{tr("Gana la política", "The policy wins")}</span>}
      </span>
    );
  };

  const childrenOf = (n: GraphNode): GraphNode[] | undefined =>
    n.id === "main" ? top.map((id) => model.nodes[id]) : n.kind === "group" ? n.children.map((c) => model.nodes[c]).filter((c) => c && visible(c)) : undefined;

  const item = (n: GraphNode, relation: string): JSX => {
    const children = childrenOf(n);
    return (
    <li
      key={n.id}
      ref={(el) => {
        if (el) items.current.set(n.id, el);
        else items.current.delete(n.id);
      }}
      role="treeitem"
      tabIndex={focus === n.id ? 0 : -1}
      aria-expanded={children ? open.has(n.id) : undefined}
      aria-selected={false}
      onKeyDown={(e) => onKeyDown(n.id, e)}
      onFocus={() => setFocus(n.id)}
    >
      {row(n, relation)}
      {children && (
        <ul role="group">
          {children.map((c) => item(c, RELATION[c.kind] ?? ""))}
        </ul>
      )}
    </li>
    );
  };

  return (
    <div className="lz-listview">
      <div className="inner">
        <h2>{tr("Estructura como lista", "Structure as a list")}</h2>
        <ul className="lz-tree" role="tree" aria-label={tr("Estructura del harness", "Harness structure")}>
          {item(model.nodes.main, model.nodes.main.subline.replace(/\n/g, " · "))}
        </ul>
        <p className="lz-hint">{tr("Flechas para moverte, Intro para inspeccionar, derecha e izquierda para desplegar grupos. L vuelve al lienzo.", "Arrow keys to move, Return to inspect, right and left to expand groups. L goes back to the canvas.")}</p>
      </div>
    </div>
  );
}
