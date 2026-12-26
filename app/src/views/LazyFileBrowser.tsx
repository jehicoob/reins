// Carga el explorador (Markdown y coloreado de sintaxis) solo cuando se abre.

import { lazy, Suspense } from "react";
import { Busy } from "../components";
import { tr } from "../i18n";

const Inner = lazy(() => import("./FileBrowser").then((m) => ({ default: m.FileBrowser })));

export function FileBrowser(props: { root: string; title?: string; onClose: () => void }) {
  return (
    <Suspense fallback={<Busy label={tr("Abriendo el explorador…", "Opening the file browser…")} />}>
      <Inner {...props} />
    </Suspense>
  );
}
