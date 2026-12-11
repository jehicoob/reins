// Carga el explorador (Markdown y coloreado de sintaxis) solo cuando se abre.

import { lazy, Suspense } from "react";
import { Busy } from "../components";

const Inner = lazy(() => import("./FileBrowser").then((m) => ({ default: m.FileBrowser })));

export function FileBrowser(props: { root: string; title?: string; onClose: () => void }) {
  return (
    <Suspense fallback={<Busy label="Abriendo el explorador…" />}>
      <Inner {...props} />
    </Suspense>
  );
}
