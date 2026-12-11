// Iconos del vocabulario de estados y controles (DESIGN.md, «Iconos»): sprite SVG propio,
// sin librería. Los iconos de estado acompañan siempre a su texto: nunca son el único
// portador del significado.

import type { ReactElement } from "react";
import type { MarkKind } from "./graph";

export type IconName = "tri" | "rhomb" | "ring" | "lock" | "layers" | "check" | "x" | "chev" | "dots" | "gear" | "key" | "error" | "plus" | "minus" | "expand" | "collapse" | "grip";

const PATHS: Record<IconName, { box: number; body: ReactElement }> = {
  tri: {
    box: 12,
    body: (
      <>
        <path d="M6 1.4 11.2 10.6H.8Z" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" />
        <path d="M6 4.8v2.6M6 8.9v.1" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
      </>
    ),
  },
  rhomb: { box: 12, body: <path d="M6 1 11 6 6 11 1 6Z" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" /> },
  ring: { box: 12, body: <circle cx="6" cy="6" r="4.3" fill="none" stroke="currentColor" strokeWidth="1.3" /> },
  lock: {
    box: 12,
    body: (
      <>
        <rect x="2.2" y="5.2" width="7.6" height="5.6" rx="1.2" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <path d="M3.9 5.2V3.9a2.1 2.1 0 0 1 4.2 0v1.3" fill="none" stroke="currentColor" strokeWidth="1.2" />
      </>
    ),
  },
  layers: {
    box: 12,
    body: (
      <>
        <path d="M6 1.5 10.5 4 6 6.5 1.5 4Z" fill="none" stroke="currentColor" strokeWidth="1.1" strokeLinejoin="round" />
        <path d="M1.5 6.6 6 9.1l4.5-2.5" fill="none" stroke="currentColor" strokeWidth="1.1" strokeLinejoin="round" />
      </>
    ),
  },
  check: { box: 12, body: <path d="M2.2 6.3 4.8 8.8 9.8 3.4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" /> },
  x: { box: 12, body: <path d="M3 3l6 6M9 3 3 9" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" /> },
  chev: { box: 12, body: <path d="M3.2 4.6 6 7.4l2.8-2.8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" /> },
  dots: {
    box: 16,
    body: (
      <>
        <circle cx="3.5" cy="8" r="1.3" fill="currentColor" />
        <circle cx="8" cy="8" r="1.3" fill="currentColor" />
        <circle cx="12.5" cy="8" r="1.3" fill="currentColor" />
      </>
    ),
  },
  gear: {
    box: 16,
    body: (
      <>
        <circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M8 1.8v1.8M8 12.4v1.8M1.8 8h1.8M12.4 8h1.8M3.6 3.6l1.3 1.3M11.1 11.1l1.3 1.3M3.6 12.4l1.3-1.3M11.1 4.9l1.3-1.3" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      </>
    ),
  },
  key: {
    box: 12,
    body: (
      <>
        <circle cx="4" cy="6" r="2.4" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <path d="M6.4 6h4.4M9.2 6v2M10.8 6v1.4" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
      </>
    ),
  },
  error: {
    box: 12,
    body: (
      <>
        <circle cx="6" cy="6" r="4.6" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <path d="M4.2 4.2l3.6 3.6M7.8 4.2 4.2 7.8" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
      </>
    ),
  },
  plus: { box: 12, body: <path d="M6 2.5v7M2.5 6h7" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" /> },
  minus: { box: 12, body: <path d="M2.5 6h7" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" /> },
  // Pantalla completa de la vista de pieza y vuelta al panel (propuesta de la vista de pieza, §9).
  expand: { box: 14, body: <path d="M8.5 1.5h4v4M5.5 12.5h-4v-4M12.5 1.5 8 6M1.5 12.5 6 8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" /> },
  collapse: { box: 14, body: <path d="M12.5 5.5h-4v-4M1.5 8.5h4v4M8.5 5.5l4-4M5.5 8.5l-4 4" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" /> },
  // Asa para reordenar filas (composicion-lienzo.md §7.3).
  grip: {
    box: 12,
    body: (
      <>
        <circle cx="4.5" cy="3" r="1" fill="currentColor" />
        <circle cx="7.5" cy="3" r="1" fill="currentColor" />
        <circle cx="4.5" cy="6" r="1" fill="currentColor" />
        <circle cx="7.5" cy="6" r="1" fill="currentColor" />
        <circle cx="4.5" cy="9" r="1" fill="currentColor" />
        <circle cx="7.5" cy="9" r="1" fill="currentColor" />
      </>
    ),
  },
};

/** Icono decorativo (`aria-hidden`): el texto que lo acompaña lleva el significado. */
export function Icon({ name, size = 12 }: { name: IconName; size?: 12 | 14 | 16 }) {
  const { box, body } = PATHS[name];
  return (
    <svg className={size === 12 ? "lz-i" : `lz-i lz-i${size}`} viewBox={`0 0 ${box} ${box}`} aria-hidden="true" focusable="false">
      {body}
    </svg>
  );
}

/** Icono de cada marcador de estado (shape §4). */
export const MARK_ICON: Record<MarkKind, IconName> = {
  error: "error",
  drift: "rhomb",
  conflict: "tri",
  "missing-env": "key",
  "not-loaded": "ring",
  quarantine: "lock",
};
