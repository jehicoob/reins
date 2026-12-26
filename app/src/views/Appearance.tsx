// Ajustes › idioma, tema y tamaño de la interfaz. Son de la ventana, no del entorno.

import { useEffect, useState } from "react";
import { errorText } from "../api";
import { Alert } from "../components";
import type { Lang } from "../i18n";
import { tr } from "../i18n";
import { ZOOM_LEVELS, changeZoom, storedZoom, windowLanguage } from "../window";

export type ThemePref = "system" | "light" | "dark";

interface Props {
  theme: ThemePref;
  onTheme: (theme: ThemePref) => void;
  /** Cambia el idioma: recarga la ventana, tras confirmar si hay cambios sin guardar. */
  onLanguage: (language: Lang | null) => void;
}

export function Appearance({ theme, onTheme, onLanguage }: Props) {
  const [language, setLanguage] = useState<Lang | "system" | null>(null);
  const [zoom, setZoom] = useState(storedZoom);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    windowLanguage
      .get()
      .then((choice) => setLanguage(choice.setting ?? "system"))
      .catch((err) => setError(errorText(err)));
  }, []);

  return (
    <div className="lz-rules" style={{ marginBottom: 16 }}>
      {error && <Alert tone="danger">{error}</Alert>}
      <Choices
        title={tr("Idioma", "Language")}
        name="lz-language"
        value={language}
        options={[
          ["system", tr("El del sistema", "Same as the system")],
          ["es", "Español"],
          ["en", "English"],
        ]}
        onChange={(value) => onLanguage(value === "system" ? null : value)}
        hint={tr(
          "También cambia el comando reins y los textos que Reins genera para tus agentes (contratos y delegación), que saldrán como cambios por aplicar. La ventana se recarga y la conversación con el asistente se vacía.",
          "It also changes the reins command and the texts Reins generates for your agents (contracts and delegation), which will show up as changes to apply. The window reloads and the conversation with the assistant is cleared.",
        )}
      />
      <Choices
        title={tr("Tema", "Theme")}
        name="lz-theme"
        value={theme}
        options={[
          ["system", tr("El del sistema", "Same as the system")],
          ["light", tr("Claro", "Light")],
          ["dark", tr("Oscuro", "Dark")],
        ]}
        onChange={onTheme}
      />
      <Choices
        title={tr("Tamaño de la interfaz", "Interface size")}
        name="lz-zoom"
        value={zoom}
        options={ZOOM_LEVELS.map((level) => [level, tr(`${level} %`, `${level}%`)])}
        onChange={(level) => {
          setError(null);
          changeZoom(level)
            .then(() => setZoom(level))
            .catch((err) => setError(errorText(err)));
        }}
      />
    </div>
  );
}

function Choices<T extends string | number>({ title, name, value, options, onChange, hint }: { title: string; name: string; value: T | null; options: [T, string][]; onChange: (value: T) => void; hint?: string }) {
  return (
    <section>
      <h3>{title}</h3>
      <div className="lz-radios" role="radiogroup" aria-label={title}>
        {options.map(([option, label]) => (
          <label key={option}>
            <input type="radio" name={name} checked={value === option} onChange={() => onChange(option)} />
            {label}
          </label>
        ))}
      </div>
      {hint && (
        <p className="lz-hint" style={{ margin: "8px 0 0" }}>
          {hint}
        </p>
      )}
    </section>
  );
}
