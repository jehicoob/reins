// Diálogos de archivo del entorno actual (docs/spec/21-windows-y-wsl.md, «Puente WSL»).
//
// Los diálogos los abre siempre la ventana (en Windows, el selector de Windows). Cuando el
// entorno es una distribución de WSL, la ruta elegida se traduce a la de la distribución
// (`wslpath -a`: `C:\Users\…` → `/mnt/c/Users/…`) antes de pasarla al núcleo. Las imágenes
// adjuntas no pasan por aquí: se leen en la ventana y llegan como contenido.

import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import type { OpenDialogOptions, SaveDialogOptions } from "@tauri-apps/plugin-dialog";
import { envApi } from "./env";

/** Como `open` de `@tauri-apps/plugin-dialog` (un solo archivo o carpeta), con la ruta del
 * entorno actual. */
export async function open(options: OpenDialogOptions & { multiple?: false }): Promise<string | null> {
  const chosen = await openDialog({ ...options, multiple: false });
  return typeof chosen === "string" ? envApi.hostPath(chosen) : null;
}

/** Como `save` de `@tauri-apps/plugin-dialog`, con la ruta del entorno actual. */
export async function save(options: SaveDialogOptions): Promise<string | null> {
  const chosen = await saveDialog(options);
  return typeof chosen === "string" ? envApi.hostPath(chosen) : null;
}
