// Controles que hacen visible lo que hoy era texto libre o «hereda»: selector de modelo,
// selector de esfuerzo con el valor resuelto, cadena de herencia y menú «Más».
// Ver docs/design/proposals/2026-11-revision-interfaz.md §7 y §5.5.

import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import type { Provider } from "./types";
import { providerName } from "./api";
import { tr } from "./i18n";

/** Paso de la cadena de herencia, del más concreto al más general. */
export interface ChainStep {
  label: string;
  value: string | null;
}

/** El primer paso con valor es el que gana. */
export function resolveChain(chain: ChainStep[]): { value: string | null; index: number } {
  const index = chain.findIndex((s) => s.value !== null && s.value !== "");
  return index === -1 ? { value: null, index: -1 } : { value: chain[index].value, index };
}

/** Modelos de Claude Code con una línea en lenguaje llano (alias documentados). */
const CLAUDE_MODELS: { id: string; name: string; note: string }[] = [
  { id: "opus", name: "Opus", note: tr("El más capaz; más lento y consume más cuota", "The most capable; slower and uses more quota") },
  { id: "sonnet", name: "Sonnet", note: tr("Equilibrio entre calidad y velocidad", "A balance of quality and speed") },
  { id: "haiku", name: "Haiku", note: tr("Rápido y económico, para tareas sencillas", "Fast and economical, for simple tasks") },
  { id: "fable", name: "Fable", note: tr("Alias admitido por Claude Code", "Alias supported by Claude Code") },
];

export const EFFORT_LABEL: Record<string, string> = {
  low: tr("Bajo", "Low"),
  medium: tr("Medio", "Medium"),
  high: tr("Alto", "High"),
  xhigh: tr("Muy alto", "Very high"),
  max: tr("Máximo", "Maximum"),
};

export const effortText = (value: string | null) => (value ? (EFFORT_LABEL[value] ?? value).toLowerCase() : null);

interface Option {
  value: string | null;
  title: string;
  note?: string;
  code?: string;
  group?: string;
}

/** Ruta corta: `~` para la carpeta personal y recorte por el centro. */
export function shortPath(path: string, home?: string, max = 60): string {
  let text = home && path.startsWith(home) ? `~${path.slice(home.length)}` : path;
  if (text.length > max) text = `${text.slice(0, max / 2 - 1)}…${text.slice(text.length - max / 2)}`;
  return text;
}

/**
 * Lista real de modelos. Cerrado muestra el valor efectivo y su origen; abierto ofrece
 * «No cambiar/Heredar» con el valor resuelto, los modelos del cliente, los usados en el
 * equipo y «Otro identificador…».
 */
export function ModelPicker({
  label,
  provider,
  value,
  onChange,
  inheritTitle,
  inherited,
  inheritedSource,
  team,
  hint,
}: {
  label: string;
  provider: Provider;
  value: string | null;
  onChange: (value: string | null) => void;
  /** «No cambiar» (agente principal) o «Heredar» (subagente). */
  inheritTitle: string;
  inherited: string | null;
  inheritedSource: string;
  team: string[];
  hint?: string;
}) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [custom, setCustom] = useState(false);
  const [active, setActive] = useState(0);
  const root = useRef<HTMLDivElement>(null);

  const builtIn = provider === "claude" ? CLAUDE_MODELS : [];
  const options: Option[] = [
    {
      value: null,
      title: inheritTitle,
      note: tr(`${inherited ? `Usa ${inherited}` : "Usa el predeterminado del cliente"} · ${inheritedSource}`, `${inherited ? `Uses ${inherited}` : "Uses the client's default"} · ${inheritedSource}`),
    },
    ...builtIn.map((m) => ({ value: m.id, title: m.name, note: m.note, code: m.id, group: tr(`Modelos de ${provider === "claude" ? "Claude Code" : "Codex"}`, `${provider === "claude" ? "Claude Code" : "Codex"} models`) })),
    ...team
      .filter((m) => m !== "inherit" && !builtIn.some((b) => b.id === m))
      .map((m) => ({ value: m, title: m, note: tr("Aparece en tu configuración", "Appears in your configuration"), group: tr("Usados en tu equipo", "Used on your computer") })),
  ];

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);

  const current = options.find((o) => o.value === value);
  const known = value === null || current !== undefined;
  const choose = (option: Option) => {
    onChange(option.value);
    setOpen(false);
    setCustom(false);
  };
  const onKey = (e: KeyboardEvent) => {
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        setOpen(true);
        setActive(Math.max(0, options.findIndex((o) => o.value === value)));
      }
      return;
    }
    if (e.key === "Escape") setOpen(false);
    if (e.key === "ArrowDown") setActive((i) => Math.min(options.length, i + 1));
    if (e.key === "ArrowUp") setActive((i) => Math.max(0, i - 1));
    if (e.key === "Enter") {
      e.preventDefault();
      if (active === options.length) {
        setCustom(true);
        setOpen(false);
      } else choose(options[active]);
    }
  };

  let lastGroup: string | undefined;
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className="picker" ref={root}>
        {custom || !known ? (
          <div className="inline-form">
            <input
              id={id}
              className="mono-input"
              autoFocus={custom}
              placeholder={tr("Identificador completo del modelo", "Full model identifier")}
              value={value ?? ""}
              onChange={(e) => onChange(e.target.value.trim() === "" ? null : e.target.value)}
            />
            <button type="button" onClick={() => setOpen(!open)} aria-label={tr("Elegir de la lista", "Choose from the list")}>
              {tr("Lista", "List")}
            </button>
          </div>
        ) : (
          <button
            id={id}
            type="button"
            className="picker-button"
            aria-haspopup="listbox"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            onKeyDown={onKey}
          >
            <span>
              {value === null ? (
                <>
                  {inheritTitle} · <strong>{inherited ?? tr("predeterminado", "default")}</strong>
                </>
              ) : (
                <strong>{current?.title ?? value}</strong>
              )}
            </span>
            <span className="origin">{value === null ? inheritedSource : tr("fijado en este perfil", "set in this profile")}</span>
          </button>
        )}
        {open && (
          <ul className="picker-list" role="listbox" aria-label={label}>
            {options.map((option, i) => {
              const header = option.group && option.group !== lastGroup ? option.group : null;
              lastGroup = option.group;
              return (
                <li key={option.value ?? "inherit"} role="presentation">
                  {header && <div className="picker-group">{header}</div>}
                  <div
                    role="option"
                    aria-selected={option.value === value}
                    className={i === active ? "picker-option active" : "picker-option"}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => choose(option)}
                  >
                    <strong>{option.title}</strong>
                    {option.code && <code>{option.code}</code>}
                    {option.note && <small>{option.note}</small>}
                  </div>
                </li>
              );
            })}
            <li role="presentation">
              <div
                role="option"
                aria-selected={false}
                className={active === options.length ? "picker-option active" : "picker-option"}
                onMouseEnter={() => setActive(options.length)}
                onClick={() => {
                  setCustom(true);
                  setOpen(false);
                }}
              >
                <strong>{tr("Otro identificador…", "Another identifier…")}</strong>
                <small>{tr("Escribe un ID completo", "Type a full ID")}</small>
              </div>
            </li>
          </ul>
        )}
      </div>
      {hint && <small className="field-hint">{hint}</small>}
    </div>
  );
}

/** Esfuerzo como control segmentado; la opción heredada muestra el valor resuelto. */
export function EffortPicker({
  label,
  value,
  onChange,
  before = [],
  after,
  ownLabel = tr("Este perfil", "This profile"),
  inheritTitle = tr("Heredar", "Inherit"),
}: {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
  /** Pasos que ganan incluso sobre el propio valor (la política corporativa). */
  before?: ChainStep[];
  /** De dónde sale si no se fija: del más concreto al más general. */
  after: ChainStep[];
  ownLabel?: string;
  inheritTitle?: string;
}) {
  const id = useId();
  const resolved = resolveChain([...before, ...after]);
  const full = [...before, { label: ownLabel, value }, ...after];
  const real = resolveChain(full);
  const levels = ["low", "medium", "high", "xhigh", "max"];
  return (
    <div className="field">
      <span id={id}>{label}</span>
      <div className="segmented" role="radiogroup" aria-labelledby={id}>
        <button type="button" role="radio" aria-checked={value === null} onClick={() => onChange(null)}>
          {inheritTitle} <span className="resolved">· {effortText(resolved.value) ?? tr("desconocido", "unknown")}</span>
        </button>
        {levels.map((level) => (
          <button key={level} type="button" role="radio" aria-checked={value === level} onClick={() => onChange(level)}>
            {EFFORT_LABEL[level]}
          </button>
        ))}
      </div>
      <Resolved value={effortText(real.value)} chain={full} unknown={tr("el predeterminado del modelo", "the model's default")} />
      <small className="field-hint">{tr("Cuánto piensa antes de responder: más esfuerzo es más lento y consume más cuota.", "How much it thinks before answering: more effort is slower and uses more quota.")}</small>
    </div>
  );
}

/** «Valor real: X ← origen · ver de dónde sale», con la cadena desplegable. */
export function Resolved({ value, chain, unknown }: { value: string | null; chain: ChainStep[]; unknown: string }) {
  const [open, setOpen] = useState(false);
  const winner = resolveChain(chain);
  return (
    <div className="resolved-line">
      {tr("Valor real: ", "Actual value: ")}<strong>{value ?? unknown}</strong>
      {winner.index >= 0 && <> ← {chain[winner.index].label.charAt(0).toLowerCase() + chain[winner.index].label.slice(1)}</>}
      {" · "}
      <button type="button" className="link-button" aria-expanded={open} onClick={() => setOpen(!open)}>
        {tr("ver de dónde sale", "see where it comes from")}
      </button>
      {open && (
        <ol className="chain">
          {chain.map((step, i) => (
            <li key={step.label} className={i === winner.index ? "wins" : undefined}>
              {step.label}: {step.value ?? tr("sin definir", "not defined")}
              {i === winner.index ? tr(" (se usa este)", " (this one is used)") : ""}
            </li>
          ))}
          {winner.index === -1 && <li className="wins">{tr("Predeterminado del cliente: desconocido para Reins (se usa este)", "Client default: unknown to Reins (this one is used)")}</li>}
        </ol>
      )}
    </div>
  );
}

/** Control segmentado accesible de una sola elección. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (value: T) => void;
}) {
  const id = useId();
  return (
    <div className="field">
      <span id={id}>{label}</span>
      <div className="segmented" role="radiogroup" aria-labelledby={id}>
        {options.map((o) => (
          <button key={o.value} type="button" role="radio" aria-checked={value === o.value} onClick={() => onChange(o.value)}>
            {o.label}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Menú «Más»: una acción visible por fila y el resto aquí. */
export function Menu({ label = tr("Más", "More"), items }: { label?: string; items: { label: string; onClick: () => void; danger?: boolean; disabled?: boolean }[] }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: globalThis.KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  if (items.length === 0) return null;
  return (
    <div className="menu" ref={root}>
      <button type="button" className="quiet" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        {label}
      </button>
      {open && (
        <ul className="menu-list" role="menu">
          {items.map((item) => (
            <li key={item.label} role="none">
              <button
                type="button"
                role="menuitem"
                className={item.danger ? "danger" : undefined}
                disabled={item.disabled}
                onClick={() => {
                  setOpen(false);
                  item.onClick();
                }}
              >
                {item.label}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Casillas de providers: lista vacía significa «todos». */
export function ProviderChecks({ value, onChange, legend = tr("Dónde se instala", "Where it is installed") }: { value: Provider[]; onChange: (providers: Provider[]) => void; legend?: string }) {
  return (
    <fieldset className="checks">
      <legend>{legend}</legend>
      {(["claude", "codex"] as Provider[]).map((p) => (
        <label key={p} className="check">
          <input
            type="checkbox"
            checked={value.length === 0 || value.includes(p)}
            onChange={(e) => {
              const current = value.length === 0 ? ["claude", "codex"] as Provider[] : value;
              const next = e.target.checked ? [...new Set([...current, p])] : current.filter((x) => x !== p);
              onChange(next.length === 2 ? [] : next);
            }}
          />
          {providerName[p]}
        </label>
      ))}
    </fieldset>
  );
}
