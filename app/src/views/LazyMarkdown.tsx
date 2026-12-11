// Carga el Markdown (react-markdown y Prism) solo cuando se muestra.

import { lazy, Suspense } from "react";

const Inner = lazy(() => import("../markdown").then((m) => ({ default: m.Markdown })));

export function Markdown({ text }: { text: string }) {
  return (
    <Suspense fallback={<p style={{ whiteSpace: "pre-wrap" }}>{text}</p>}>
      <Inner text={text} />
    </Suspense>
  );
}
