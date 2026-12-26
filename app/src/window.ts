// Preferencias de la ventana, comunes a todos los entornos: idioma y tamaño de la interfaz.
//
// El idioma lo guarda el núcleo de este equipo, para que el CLI y los textos que genera Reins
// sigan el mismo. El tamaño es solo de la ventana y usa el zoom del webview: las medidas, los
// puntos de corte y el puntero se ajustan solos.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { Lang } from "./i18n";

/** Idioma de los ajustes (`null`, el del sistema) y el que se usa. */
export interface LanguageChoice {
  setting: Lang | null;
  effective: Lang;
}

export const windowLanguage = {
  get: () => invoke<LanguageChoice>("get_language"),
  set: (language: Lang | null) => invoke<LanguageChoice>("set_language", { language }),
};

/** Tamaños de la interfaz que se pueden elegir, en porcentaje. */
export const ZOOM_LEVELS = [80, 90, 100, 110, 125, 150] as const;
const ZOOM_KEY = "reins.zoom";

export function storedZoom(): number {
  try {
    const value = Number(JSON.parse(localStorage.getItem(ZOOM_KEY) ?? "100"));
    return ZOOM_LEVELS.some((z) => z === value) ? value : 100;
  } catch {
    return 100;
  }
}

/** Aplica el tamaño guardado. En 100 % no hace falta al arrancar. */
export function applyStoredZoom() {
  const zoom = storedZoom();
  if (zoom !== 100) void setWebviewZoom(zoom).catch(() => {});
}

/** Cambia el tamaño y lo recuerda. */
export async function changeZoom(percent: number) {
  await setWebviewZoom(percent);
  try {
    localStorage.setItem(ZOOM_KEY, JSON.stringify(percent));
  } catch {
    // Sin almacenamiento: dura lo que la ventana.
  }
}

const setWebviewZoom = (percent: number) => getCurrentWebview().setZoom(percent / 100);
