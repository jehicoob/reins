// Adjuntar imágenes a un mensaje: botón, pegar desde el portapapeles y arrastrar archivos.
// Las imágenes viajan en base64 y el núcleo las valida (tipo, número y tamaño).

import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { type ClipboardEvent, useEffect } from "react";
import { api, errorText } from "./api";
import type { ImageInput } from "./types";
import { tr } from "./i18n";

export const MAX_IMAGES = 4;

/** Lee un archivo de imagen del navegador (pegado) como base64 sin el prefijo `data:`. */
function readFile(file: File): Promise<ImageInput> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      resolve({ media_type: file.type || "image/png", data: url.slice(url.indexOf(",") + 1) });
    };
    reader.onerror = () => reject(new Error(tr("no se pudo leer la imagen", "could not read the image")));
    reader.readAsDataURL(file);
  });
}

/** Imágenes del portapapeles, si las hay (para `onPaste`). */
export async function imagesFromPaste(event: ClipboardEvent): Promise<ImageInput[]> {
  const files = [...event.clipboardData.files].filter((f) => f.type.startsWith("image/"));
  if (files.length > 0) event.preventDefault();
  return Promise.all(files.map(readFile));
}

/** Elige imágenes con el diálogo del sistema. */
export async function pickImages(): Promise<ImageInput[]> {
  const chosen = await openDialog({ multiple: true, filters: [{ name: tr("Imágenes", "Images"), extensions: ["png", "jpg", "jpeg", "gif", "webp"] }] });
  const paths = Array.isArray(chosen) ? chosen : typeof chosen === "string" ? [chosen] : [];
  return Promise.all(paths.map((p) => api.imageFromPath(p)));
}

/** Archivos de imagen soltados sobre la ventana (Tauri entrega las rutas). */
export function useImageDrop(enabled: boolean, onImages: (images: ImageInput[]) => void, onError: (text: string) => void) {
  useEffect(() => {
    if (!enabled) return;
    let off: (() => void) | undefined;
    let disposed = false;
    listen<{ paths: string[] }>("tauri://drag-drop", (e) => {
      const paths = (e.payload.paths ?? []).filter((p) => /\.(png|jpe?g|gif|webp)$/i.test(p));
      if (paths.length === 0) return;
      Promise.all(paths.map((p) => api.imageFromPath(p)))
        .then(onImages)
        .catch((err) => onError(errorText(err)));
    }).then((u) => (disposed ? u() : (off = u)));
    return () => {
      disposed = true;
      off?.();
    };
  }, [enabled, onImages, onError]);
}

/** Miniaturas de las imágenes adjuntas, con botón para quitar cada una. */
export function Thumbnails({ images, onRemove }: { images: ImageInput[]; onRemove?: (index: number) => void }) {
  if (images.length === 0) return null;
  return (
    <div className="thumbs">
      {images.map((image, i) => (
        <span key={i} className="thumb">
          <img src={`data:${image.media_type};base64,${image.data}`} alt={tr(`Imagen adjunta ${i + 1}`, `Attached image ${i + 1}`)} />
          {onRemove && (
            <button type="button" className="quiet" aria-label={tr(`Quitar imagen ${i + 1}`, `Remove image ${i + 1}`)} onClick={() => onRemove(i)}>
              {tr("Quitar", "Remove")}
            </button>
          )}
        </span>
      ))}
    </div>
  );
}
