// Entornos (docs/spec/21-windows-y-wsl.md, «Entornos»): `local` (la máquina de la app) y, en
// Windows, `wsl:<distribución>` por cada distribución de WSL2.
//
// El entorno actual vive aquí, fuera de React: `api.ts` lo consulta en cada llamada para
// enrutarla, sin cambiar las firmas que usan los componentes. Cambiar de entorno vuelve a
// montar la interfaz entera (`Root` en `main.tsx`), así que nada se queda con datos del
// entorno anterior.

import { invoke } from "@tauri-apps/api/core";
import type { Provider } from "./types";

/** Entorno que se puede elegir (comando `list_environments`). */
export interface Environment {
  /** `local` o `wsl:<distribución>`. */
  id: string;
  /** «Windows», «macOS», «Linux» o «Ubuntu (WSL)». */
  label: string;
  kind: "local" | "wsl";
  /** Reins puede gestionarlo (no, en una distribución de WSL 1). */
  usable: boolean;
  /** Se puede usar sin preparar nada (en WSL: el CLI ya está comprobado en esta sesión). */
  ready: boolean;
  /** Por qué no se puede usar (WSL 1) o el último error al prepararlo. */
  error: string | null;
}

const KEY = "reins.env";
let current = readStored();

function readStored(): string {
  try {
    const raw = localStorage.getItem(KEY);
    return raw ? (JSON.parse(raw) as string) : "local";
  } catch {
    return "local";
  }
}

/** Entorno al que van ahora las llamadas de `api.ts`. */
export function currentEnv(): string {
  return current;
}

/** Cambia el entorno de las llamadas y lo recuerda para la próxima vez. */
export function setCurrentEnv(id: string) {
  current = id;
  try {
    localStorage.setItem(KEY, JSON.stringify(id));
  } catch {
    // Sin almacenamiento: se recuerda mientras dure la ventana.
  }
}

/** Nombre corto de la distribución: «Ubuntu (WSL)» → «Ubuntu». */
export function shortLabel(env: Environment): string {
  return env.kind === "wsl" ? env.id.slice("wsl:".length) : env.label;
}

/** Clave de almacenamiento propia del entorno actual (preferencias por entorno). */
export function envKey(key: string): string {
  return current === "local" ? key : `${current}.${key}`;
}

/** Memoria de la sesión por entorno (conversaciones del asistente): sobrevive al cambio de
 * entorno, que vuelve a montar la interfaz, pero no al cierre de la ventana. */
const memory = new Map<string, unknown>();
export function envMemory<T>(key: string, fallback: T): T {
  return (memory.get(`${current}|${key}`) as T | undefined) ?? fallback;
}
export function setEnvMemory(key: string, value: unknown) {
  memory.set(`${current}|${key}`, value);
}

export const envApi = {
  list: () => invoke<Environment[]>("list_environments"),
  /** En WSL, instala o actualiza el CLI de la distribución. */
  prepare: (env: string) => invoke<{ installed: boolean }>("env_prepare", { env }),
  /** Ruta de un archivo elegido en la ventana, vista desde el entorno actual. */
  hostPath: (path: string) => (current === "local" ? Promise.resolve(path) : invoke<string>("env_host_path", { env: current, path })),
  /** Clientes con ejecutable en un entorno. */
  clients: (env: string) => invoke<Provider[]>("env_clients", { env }),
};
