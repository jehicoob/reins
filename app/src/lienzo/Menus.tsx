// Menús accesibles (perfil y «⋯») y «Ir a…» (⌘P). Teclado: flechas para recorrer, Intro para
// elegir y Esc para cerrar devolviendo el foco al botón que abrió el menú.

import { useEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { Sheet } from "./Sheet";
import { tr } from "../i18n";

export type MenuItem =
  | { kind: "item"; label: string; hint?: string; disabled?: boolean; run: () => void }
  | { kind: "radio" | "checkbox"; label: string; hint?: string; checked: boolean; run: () => void }
  | { kind: "separator" }
  | { kind: "heading"; label: string };

interface MenuProps {
  anchor: HTMLElement;
  items: MenuItem[];
  label: string;
  align?: "start" | "end";
  onClose: () => void;
}

export function Menu({ anchor, items, label, align = "start", onClose }: MenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const rect = anchor.getBoundingClientRect();
  const style = align === "end" ? { top: rect.bottom + 6, right: window.innerWidth - rect.right } : { top: rect.bottom + 6, left: rect.left };

  useEffect(() => {
    ref.current?.querySelector<HTMLButtonElement>("[role^='menuitem']:not([disabled])")?.focus();
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node) && e.target !== anchor) close();
    };
    window.addEventListener("pointerdown", onDown);
    return () => window.removeEventListener("pointerdown", onDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const close = (refocus = true) => {
    onClose();
    if (refocus) anchor.focus({ preventScroll: true });
  };

  const onKey = (e: KeyboardEvent) => {
    const buttons = [...(ref.current?.querySelectorAll<HTMLButtonElement>("[role^='menuitem']:not([disabled])") ?? [])];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") buttons[(i + 1) % buttons.length]?.focus();
    else if (e.key === "ArrowUp") buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
    else if (e.key === "Home") buttons[0]?.focus();
    else if (e.key === "End") buttons[buttons.length - 1]?.focus();
    else if (e.key === "Escape" || e.key === "Tab") close(e.key === "Escape");
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <div ref={ref} className="lz-menu" role="menu" aria-label={label} style={style} onKeyDown={onKey}>
      {items.map((item, i) => {
        if (item.kind === "separator") return <hr key={i} />;
        if (item.kind === "heading") return <div key={i} className="lz-mhead">{item.label}</div>;
        const role = item.kind === "radio" ? "menuitemradio" : item.kind === "checkbox" ? "menuitemcheckbox" : "menuitem";
        return (
          <button
            key={i}
            type="button"
            role={role}
            aria-checked={item.kind === "item" ? undefined : item.checked}
            disabled={item.kind === "item" ? item.disabled : false}
            onClick={() => {
              close(false);
              item.run();
            }}
          >
            <span>{item.label}</span>
            {item.hint && <span className="lz-hint" style={{ margin: 0 }}>{item.hint}</span>}
          </button>
        );
      })}
    </div>
  );
}

const GROUPS = { pieces: tr("Piezas", "Pieces"), screens: tr("Pantallas", "Screens"), actions: tr("Acciones", "Actions") };

export interface Command {
  group: keyof typeof GROUPS;
  label: string;
  hint?: string;
  run: () => void;
}

/** «Ir a…»: buscador de piezas, hojas y acciones. */
export function CommandMenu({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const results = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = q ? commands.filter((c) => c.label.toLowerCase().includes(q)) : commands.filter((c) => c.group !== "pieces");
    return list.slice(0, 12);
  }, [commands, query]);

  useEffect(() => input.current?.focus(), []);
  useEffect(() => setActive(0), [query]);

  const pick = (c: Command | undefined) => {
    if (!c) return;
    onClose();
    window.setTimeout(c.run, 0);
  };

  let last = "";
  return (
    <Sheet title={tr("Ir a…", "Go to…")} onClose={onClose}>
      <div className="lz-cmd">
        <label htmlFor="lz-cmd-input" className="lz-sr">
          {tr("Buscar piezas, pantallas y acciones", "Search pieces, screens and actions")}
        </label>
        <input
          id="lz-cmd-input"
          ref={input}
          value={query}
          placeholder={tr("Busca una pieza, una pantalla o una acción", "Search for a piece, a screen or an action")}
          role="combobox"
          aria-expanded="true"
          aria-controls="lz-cmd-list"
          aria-activedescendant={results[active] ? `lz-cmd-${active}` : undefined}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") setActive((a) => Math.min(results.length - 1, a + 1));
            else if (e.key === "ArrowUp") setActive((a) => Math.max(0, a - 1));
            else if (e.key === "Enter") pick(results[active]);
            else return;
            e.preventDefault();
          }}
        />
        <ul id="lz-cmd-list" role="listbox" aria-label={tr("Resultados", "Results")}>
          {results.length === 0 && <li className="lz-hint">{tr("Nada coincide con «", "Nothing matches “")}{query}{tr("»", "”")}.</li>}
          {results.map((c, i) => {
            const header = c.group !== last ? GROUPS[c.group] : null;
            last = c.group;
            return (
              <li key={`${c.group}:${c.label}`}>
                {header && <div className="grp">{header}</div>}
                <button id={`lz-cmd-${i}`} type="button" role="option" aria-selected={i === active} onMouseEnter={() => setActive(i)} onClick={() => pick(c)}>
                  <span>{c.label}</span>
                  {c.hint && <span className="k">{c.hint}</span>}
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </Sheet>
  );
}
