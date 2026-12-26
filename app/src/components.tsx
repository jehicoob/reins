// Componentes compartidos: etiquetas de estado, avisos, secciones y estados vacíos.
// Los colores salen de los roles semánticos de `styles/theme.css`.

import { Component, type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import type { DiffLine, Finding, Origin, Provider } from "./types";
import { tr } from "./i18n";

export type Tone = "neutral" | "success" | "warning" | "danger" | "info" | "accent";

/** Etiqueta corta con texto: el color nunca es el único portador del significado. */
export function Badge({ tone = "neutral", children }: { tone?: Tone; children: ReactNode }) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

/** Etiqueta de la capa de origen de un valor. */
export function OriginBadge({ origin }: { origin: Origin }) {
  return origin === "corporate" ? <Badge tone="accent">{tr("corporativa", "corporate")}</Badge> : <Badge>personal</Badge>;
}

/** Aviso en bloque. `role="alert"` solo para errores, para no saturar a los lectores de pantalla. */
export function Alert({ tone, children }: { tone: Exclude<Tone, "accent" | "neutral">; children: ReactNode }) {
  return (
    <div className={`alert alert-${tone}`} role={tone === "danger" ? "alert" : "status"}>
      {children}
    </div>
  );
}

/** Sección con título y acciones opcionales a la derecha. */
export function Section({ title, actions, children }: { title: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="section">
      <header className="section-head">
        <h2>{title}</h2>
        {actions && <div className="section-actions">{actions}</div>}
      </header>
      {children}
    </section>
  );
}

/** "1 subagente" / "3 subagentes": concordancia en singular y plural. */
export function count(n: number, singular: string, plural: string): string {
  return `${n} ${n === 1 ? singular : plural}`;
}

/** Texto para cuando una lista está vacía. */
export function Empty({ children }: { children: ReactNode }) {
  return <p className="empty">{children}</p>;
}

/** Ruta legible: `~` en lugar de la carpeta personal, también dentro de una frase. */
export function tildePath(text: string): string {
  return text.replace(/(^|\s)\/(?:Users|home)\/[^/\s]+(?=\/|$)/g, "$1~");
}

/** Segundos transcurridos desde `start`, refrescados cada 250 ms mientras está montado. */
export function Elapsed({ start }: { start: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);
  return <>{Math.max(0, Math.floor((now - start) / 1000))}</>;
}

/** Trabajo real en curso. A partir de 2 s enseña el tiempo; nunca un avance simulado. */
export function Busy({ label }: { label: string }) {
  const [start] = useState(Date.now);
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = window.setTimeout(() => setSlow(true), 2000);
    return () => window.clearTimeout(t);
  }, []);
  return (
    <p className="busy">
      <span role="status">{label}</span>
      {slow && (
        <span aria-hidden="true">
          <Elapsed start={start} /> s
        </span>
      )}
    </p>
  );
}

/**
 * Botón de una acción que no se puede deshacer: el primer clic pide confirmación en el mismo
 * sitio. El foco pasa a «Cancelar» para que repetir Intro no la ejecute.
 */
export function ConfirmButton({
  label,
  confirmLabel,
  detail,
  onConfirm,
}: {
  label: string;
  confirmLabel: string;
  /** Qué se pierde, en una frase. */
  detail: string;
  onConfirm: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const cancelled = useRef(false);
  const detailId = useId();
  useEffect(() => {
    if (!asking && cancelled.current) trigger.current?.focus();
    cancelled.current = false;
  }, [asking]);
  if (!asking)
    return (
      <button ref={trigger} type="button" className="danger" onClick={() => setAsking(true)}>
        {label}
      </button>
    );
  return (
    <span className="confirm-inline" role="group" aria-label={label}>
      <span id={detailId}>{detail}</span>
      <button
        type="button"
        autoFocus
        aria-describedby={detailId}
        onClick={() => {
          cancelled.current = true;
          setAsking(false);
        }}
      >
        {tr("Cancelar", "Cancel")}
      </button>
      <button
        type="button"
        className="danger"
        onClick={() => {
          setAsking(false);
          onConfirm();
        }}
      >
        {confirmLabel}
      </button>
    </span>
  );
}

const levelLabel: Record<Finding["level"], string> = { error: "Error", warning: tr("Aviso", "Warning"), info: "Info" };
const levelTone: Record<Finding["level"], Tone> = { error: "danger", warning: "warning", info: "info" };

/** Lista de hallazgos de validación, de más a menos grave. */
export function Findings({ findings }: { findings: Finding[] }) {
  if (findings.length === 0) return <Empty>{tr("Sin hallazgos de validación.", "No validation findings.")}</Empty>;
  const order = { error: 0, warning: 1, info: 2 };
  const sorted = [...findings].sort((a, b) => order[a.level] - order[b.level]);
  return (
    <ul className="rows">
      {sorted.map((f, i) => (
        <li key={i} className="row">
          <Badge tone={levelTone[f.level]}>{levelLabel[f.level]}</Badge>
          <div className="row-body">
            <div className="row-title">
              <code>{f.subject}</code>
              {f.provider && <span className="muted"> · {f.provider}</span>}
            </div>
            <p>{f.message}</p>
          </div>
        </li>
      ))}
    </ul>
  );
}

// ---------------------------------------------------------------- 0.2

/** Diferencia línea a línea: añadidas en verde y eliminadas tachadas en rojo. Los tramos
 * largos sin cambios se pliegan, dejando tres líneas de contexto a cada lado. */
export function DiffView({ lines }: { lines: DiffLine[] }) {
  const changed = lines.filter((l) => l.kind !== "same").length;
  if (changed === 0) return <Empty>{tr("Sin cambios.", "No changes.")}</Empty>;
  const CONTEXT = 3;
  const near = (i: number) =>
    lines.slice(Math.max(0, i - CONTEXT), i + CONTEXT + 1).some((l) => l.kind !== "same");
  const out: ReactNode[] = [];
  let folded = 0;
  lines.forEach((line, i) => {
    if (line.kind === "same" && !near(i)) {
      folded += 1;
      return;
    }
    if (folded > 0) {
      out.push(
        <span key={`fold-${i}`} className="diff-fold">
          {tr(`  … ${folded} líneas sin cambios …\n`, `  … ${folded} unchanged lines …\n`)}
        </span>,
      );
      folded = 0;
    }
    out.push(
      <span key={i} className={`diff-${line.kind}`}>
        {line.kind === "added" ? "+ " : line.kind === "removed" ? "- " : "  "}
        {line.text}
        {"\n"}
      </span>,
    );
  });
  if (folded > 0) {
    out.push(
      <span key="fold-end" className="diff-fold">
        {tr(`  … ${folded} líneas sin cambios …\n`, `  … ${folded} unchanged lines …\n`)}
      </span>,
    );
  }
  return (
    <pre className="diff" aria-label={tr(`${changed} líneas cambiadas`, `${changed} changed lines`)}>
      {out}
    </pre>
  );
}

/** Selector de agente entre los providers detectados. */
export function AgentPicker({
  value,
  onChange,
  available,
  label = tr("Agente", "Agent"),
}: {
  value: Provider | null;
  onChange: (provider: Provider) => void;
  available: Provider[];
  label?: string;
}) {
  if (available.length === 0) return <p className="muted">{tr("No hay ningún agente instalado (Claude Code o Codex).", "No agent is installed (Claude Code or Codex).")}</p>;
  return (
    <label className="field inline">
      <span>{label}</span>
      <select value={value ?? ""} onChange={(e) => onChange(e.target.value as Provider)}>
        <option value="" disabled>
          {tr("Elige uno", "Choose one")}
        </option>
        {available.map((p) => (
          <option key={p} value={p}>
            {p === "claude" ? "Claude Code" : "Codex"}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Pestañas accesibles (patrón ARIA «tabs»): botones con `aria-selected`, tabindex itinerante
 * (solo la pestaña activa está en el orden de tabulación) y ← → / Inicio / Fin para cambiar.
 * Con `idPrefix`, cada pestaña lleva `id` = `<prefijo>-tab-<id>` y `aria-controls` =
 * `<prefijo>-<id>`, que es el `id` que debe tener su panel (`role="tabpanel"`). */
export function Tabs<T extends string>({
  tabs,
  current,
  onChange,
  idPrefix,
  label,
}: {
  tabs: { id: T; label: string }[];
  current: T;
  onChange: (id: T) => void;
  idPrefix?: string;
  /** Nombre accesible del grupo de pestañas. */
  label?: string;
}) {
  const onKey = (e: KeyboardEvent<HTMLButtonElement>) => {
    const i = tabs.findIndex((t) => t.id === current);
    const next =
      e.key === "ArrowRight" ? (i + 1) % tabs.length : e.key === "ArrowLeft" ? (i - 1 + tabs.length) % tabs.length : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : -1;
    if (next < 0) return;
    e.preventDefault();
    onChange(tabs[next].id);
    // El foco sigue a la pestaña elegida (activación automática).
    const list = e.currentTarget.parentElement;
    window.requestAnimationFrame(() => list?.querySelectorAll<HTMLButtonElement>("[role='tab']")[next]?.focus());
  };
  return (
    <div className="tabs" role="tablist" aria-label={label}>
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          role="tab"
          id={idPrefix ? `${idPrefix}-tab-${t.id}` : undefined}
          aria-controls={idPrefix ? `${idPrefix}-${t.id}` : undefined}
          aria-selected={t.id === current}
          tabIndex={t.id === current ? 0 : -1}
          className="tab"
          onClick={() => onChange(t.id)}
          onKeyDown={onKey}
        >
          {t.label}
        </button>
      ))}
    </div>
  );
}

/** Campo de texto con etiqueta. La ayuda y el error se enlazan con `aria-describedby`
 * para que no formen parte del nombre accesible del campo. */
export function TextField({
  label,
  value,
  onChange,
  placeholder,
  error,
  hint,
  multiline = false,
  rows = 4,
  mono = false,
  suggestions,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  error?: string | null;
  hint?: string;
  multiline?: boolean;
  rows?: number;
  mono?: boolean;
  /** Valores sugeridos (lista desplegable que sigue admitiendo texto libre). */
  suggestions?: string[];
}) {
  const id = useId();
  const noteId = `${id}-note`;
  const note = error ?? hint;
  const common = {
    id,
    className: mono ? "mono-input" : undefined,
    value,
    placeholder,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": note ? noteId : undefined,
  };
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {multiline ? (
        <textarea {...common} rows={rows} onChange={(e) => onChange(e.target.value)} />
      ) : (
        <input
          {...common}
          list={suggestions?.length ? `${id}-list` : undefined}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
      {!multiline && suggestions && suggestions.length > 0 && (
        <datalist id={`${id}-list`}>
          {suggestions.map((s) => (
            <option key={s} value={s} />
          ))}
        </datalist>
      )}
      {note && (
        <small id={noteId} className={error ? "field-error" : "field-hint"}>
          {note}
        </small>
      )}
    </div>
  );
}

/** Lista desplegable con etiqueta; `note` marca, por ejemplo, un ajuste fijado por la política. */
export function SelectField<T extends string>({
  label,
  value,
  options,
  onChange,
  disabled = false,
  note,
  hint,
}: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  disabled?: boolean;
  note?: string;
  /** Explicación breve bajo la lista. */
  hint?: string;
}) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <select
        id={id}
        value={value}
        disabled={disabled}
        aria-describedby={note ? `${id}-note` : undefined}
        onChange={(e) => onChange(e.target.value as T)}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      {note && (
        <small id={`${id}-note`} className="field-hint">
          <Badge tone="accent">{note}</Badge>
        </small>
      )}
      {hint && <small className="field-hint">{hint}</small>}
    </div>
  );
}

/** Contiene el fallo de una vista: muestra el error en lugar de dejar la ventana vacía.
 * Se reinicia al cambiar de vista (la `key` del llamador). */
export class ViewBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  render() {
    if (this.state.error) {
      return (
        <Alert tone="danger">
          <strong>{tr("Esta pantalla falló al mostrarse.", "This screen failed to display.")}</strong>{tr(" Las demás siguen disponibles en el menú. Detalle:", " The others are still available in the menu. Details:")}{" "}
          <code>{this.state.error.message}</code>
        </Alert>
      );
    }
    return this.props.children;
  }
}
