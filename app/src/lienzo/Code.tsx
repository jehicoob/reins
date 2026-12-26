// Código con números de línea y diferencias por línea (DESIGN.md, «Código y diferencias»).
// Las líneas añadidas y quitadas llevan siempre su signo (+ / −) además del color.

import { tr } from "../i18n";

export interface CodeLine {
  text: string;
  op: " " | "+" | "-";
}

/** Diferencia por líneas (LCS). Para archivos muy grandes devuelve el texto nuevo sin marcar. */
export function lineDiff(before: string | null, after: string | null): CodeLine[] {
  const a = (before ?? "").split("\n");
  const b = (after ?? "").split("\n");
  if (before === null) return b.map((text) => ({ text, op: "+" }));
  if (after === null) return a.map((text) => ({ text, op: "-" }));
  if (a.length * b.length > 4_000_000) return b.map((text) => ({ text, op: " " }));
  const n = a.length;
  const m = b.length;
  // Tabla de longitudes de la subsecuencia común más larga, de atrás hacia delante.
  const table: Uint32Array[] = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    }
  }
  const out: CodeLine[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      out.push({ text: a[i], op: " " });
      i++;
      j++;
    } else if (table[i + 1][j] >= table[i][j + 1]) {
      out.push({ text: a[i++], op: "-" });
    } else {
      out.push({ text: b[j++], op: "+" });
    }
  }
  while (i < n) out.push({ text: a[i++], op: "-" });
  while (j < m) out.push({ text: b[j++], op: "+" });
  return out;
}

/** Solo las líneas cambiadas y `context` líneas alrededor; el resto se resume. */
export function compact(lines: CodeLine[], context = 3): (CodeLine | { gap: number })[] {
  const keep = new Set<number>();
  lines.forEach((l, i) => {
    if (l.op !== " ") for (let k = Math.max(0, i - context); k <= Math.min(lines.length - 1, i + context); k++) keep.add(k);
  });
  if (keep.size === 0) return lines.slice(0, 40);
  const out: (CodeLine | { gap: number })[] = [];
  let gap = 0;
  lines.forEach((l, i) => {
    if (keep.has(i)) {
      if (gap) out.push({ gap });
      gap = 0;
      out.push(l);
    } else gap++;
  });
  if (gap) out.push({ gap });
  return out;
}

export function Code({ lines, wrap = true, label }: { lines: (CodeLine | { gap: number })[]; wrap?: boolean; label?: string }) {
  let n = 0;
  return (
    <pre className={wrap ? "lz-code wrap" : "lz-code"} aria-label={label}>
      {lines.map((l, i) => {
        if ("gap" in l) {
          n += l.gap;
          return (
            <div key={i} className="ln">
              <i />
              <em />
              <span className="lz-muted">… {l.gap}{tr(" líneas sin cambios", " unchanged lines")}</span>
            </div>
          );
        }
        if (l.op !== "-") n++;
        return (
          <div key={i} className={l.op === "+" ? "ln add" : l.op === "-" ? "ln del" : "ln"}>
            <i>{l.op === "-" ? "" : n}</i>
            <em>
              {l.op === "+" ? <><span className="lz-sr">{tr("añadida ", "added ")}</span>+</> : l.op === "-" ? <><span className="lz-sr">{tr("quitada ", "removed ")}</span>−</> : null}
            </em>
            <span>{l.text}</span>
          </div>
        );
      })}
    </pre>
  );
}
