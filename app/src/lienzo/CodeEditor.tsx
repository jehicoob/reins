// Editor de texto de la vista de pieza (`.lz-editor`, DESIGN.md): un `textarea` con un canal de
// números de línea que usa la misma métrica que `.lz-code` (Geist Mono 12,5 px, líneas de 20 px,
// canal de 44 px). Sin dependencias: no colorea la sintaxis.
//
// Accesibilidad: el canal es decorativo (`aria-hidden`); el error de una línea se marca en
// `--err` en el canal y su texto, fuera del componente, se enlaza con `aria-describedby`.
// `Tab` conserva su comportamiento nativo (mueve el foco) para no atrapar el teclado: la
// sangría se escribe con espacios. `Esc` no se usa aquí: lo gestiona la vista.

import { useMemo } from "react";

/** Alto de una línea en píxeles (igual que `.lz-editor textarea` en lienzo.css). */
const LINE = 20;

interface Props {
  value: string;
  onChange?: (value: string) => void;
  /** Nombre accesible, p. ej. «Instrucciones de ui-designer (cuerpo de claude.md)». */
  label: string;
  readOnly?: boolean;
  /** Línea (desde 1) con un error de lectura. */
  errorLine?: number | null;
  /** `id` del texto que explica el error. */
  describedBy?: string;
  /** Alto mínimo en píxeles. */
  minHeight?: number;
}

export function CodeEditor({ value, onChange, label, readOnly = false, errorLine = null, describedBy, minHeight = 300 }: Props) {
  const lines = useMemo(() => value.split("\n").length, [value]);
  // El textarea crece con el texto: el panel desplaza y el canal nunca se desalinea. Se suma el
  // relleno vertical y el sitio de una posible barra de desplazamiento horizontal.
  const height = Math.max(minHeight, lines * LINE + 16 + 14);
  return (
    <div className={readOnly ? "lz-editor ro" : "lz-editor"} style={{ minHeight: height }}>
      <pre className="gut" aria-hidden="true">
        {Array.from({ length: lines }, (_, i) =>
          i + 1 === errorLine ? (
            <b key={i}>
              {i + 1}
              {"\n"}
            </b>
          ) : (
            `${i + 1}\n`
          ),
        )}
      </pre>
      <textarea
        value={value}
        aria-label={label}
        aria-describedby={describedBy}
        aria-invalid={errorLine ? true : undefined}
        readOnly={readOnly}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        wrap="off"
        style={{ height }}
        onChange={(e) => onChange?.(e.target.value)}
      />
    </div>
  );
}
