// Archivos que Reins escribe para una pieza (o para todo el perfil): lo comparten el cajón de
// archivos y la pestaña «Lo que se escribe» de la vista de pieza. Lee del plan del núcleo qué
// destinos tiene cada pieza y, cuando hace falta, el contenido actual del disco para enseñarlo o
// compararlo. No calcula nada que no venga del núcleo.

import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type { Op, OpKind, Plan, Provider } from "../types";
import { lineDiff } from "./Code";
import type { CodeLine } from "./Code";
import { nodeForOp } from "./graph";

/** Un archivo de destino del plan. */
export interface FileEntry {
  id: string;
  label: string;
  path: string;
  provider: Provider;
  op: OpKind | null;
  /** Texto corto del estado («Crear», «Actualizar», «Cambió fuera»…); `null` si está al día. */
  tag: string | null;
  before: string | null;
  after: string | null;
  /** El destino es el archivo entero (no una entrada dentro de un archivo compartido). */
  wholeFile: boolean;
  /** Operación del plan de la que sale (para comparar o sustituir una deriva). */
  source: Op | null;
}

export const TAG: Record<string, string> = { create: "Crear", update: "Actualizar", remove: "Quitar", conflict: "Cambió fuera" };

/** Texto corto de un destino que Reins no puede tocar, según el motivo del núcleo. */
export const conflictTag = (op: Op): string => (op.cause === "unmanaged" ? "Ya existe" : op.cause === "other_manager" ? "De otro gestor" : "Cambió fuera");

/** Estado de un destino en palabras de la vista de pieza (§6 de la propuesta). */
export function entryState(entry: FileEntry): string {
  if (entry.op === "conflict") {
    const cause = entry.source?.cause;
    return cause === "unmanaged" ? "Ya existe, no es de Reins" : cause === "other_manager" ? "Lo gestiona otra herramienta" : "Cambió fuera de Reins";
  }
  if (entry.op && entry.op !== "unchanged") return "Actualizar al aplicar";
  return "Al día";
}

/** Entradas del plan que pertenecen a `node` (todas si es `null`). */
export function planEntries(plan: Plan | null, node: string | null): FileEntry[] {
  // El agente principal incluye sus instrucciones (CLAUDE.md, AGENTS.md…), primero: son su
  // archivo principal, aunque en el lienzo tengan nodo propio.
  const belongs = (o: Op) => {
    if (!node) return true;
    const n = nodeForOp(o);
    return n === node || (node === "main" && n === "instructions");
  };
  const rank = (o: Op) => (node === "main" && nodeForOp(o) === "instructions" ? 0 : 1);
  return (plan?.ops ?? [])
    .filter(belongs)
    .filter((o) => !o.path.includes("/skills/") || node)
    .sort((a, b) => rank(a) - rank(b))
    .map((o) => ({
      id: o.id,
      label: o.label,
      path: o.path,
      provider: o.provider,
      op: o.op,
      tag: o.op === "unchanged" ? null : o.op === "conflict" ? conflictTag(o) : TAG[o.op],
      before: null,
      after: o.preview,
      wholeFile: o.id.endsWith("#file") || o.id.endsWith("#link"),
      source: o,
    }));
}

/** Pie de foto y líneas que se enseñan para un destino, con el disco si se ha leído. */
export function entryView(entry: FileEntry, disk: string | null | undefined): { caption: string; lines: CodeLine[] | null } {
  if (entry.op === "conflict") {
    return {
      caption: disk === undefined ? "Leyendo el archivo…" : "− lo que hay ahora en el disco · + lo que escribe Reins",
      lines: typeof disk === "string" ? lineDiff(disk, entry.after ?? "") : null,
    };
  }
  if (entry.after === null) {
    // Sin contenido en el plan: si está al día, el archivo del disco es lo que escribe Reins.
    const caption = entry.tag ? `${entry.tag} al aplicar` : disk === undefined ? "Leyendo el archivo…" : "Al día · así está en el disco";
    return { caption, lines: typeof disk === "string" ? disk.split("\n").map((text) => ({ text, op: " " as const })) : null };
  }
  const caption = entry.tag ? `${entry.tag} al aplicar` : "Al día";
  const lines =
    entry.wholeFile && disk !== undefined && entry.tag === "Actualizar"
      ? lineDiff(disk ?? "", entry.after)
      : entry.after.split("\n").map((text) => ({ text, op: " " as const }));
  return { caption, lines };
}

/**
 * Destinos de una pieza (`node`, o todo si es `null`) con el elegido y el contenido del disco.
 * Con `enabled` falso no hace nada (para llamarlo siempre desde un componente con varios modos).
 */
export function usePieceFiles(node: string | null, plan: Plan | null, enabled = true) {
  const entries = useMemo(() => (enabled ? planEntries(plan, node) : []), [enabled, plan, node]);
  const [current, setCurrent] = useState<string | null>(entries[0]?.id ?? null);
  const [disk, setDisk] = useState<Record<string, string | null>>({});

  useEffect(() => {
    setCurrent((c) => (c && entries.some((e) => e.id === c) ? c : entries[0]?.id ?? null));
  }, [entries]);

  const entry = entries.find((e) => e.id === current) ?? null;

  // El contenido actual del disco: para comparar (archivos completos y derivas) y para enseñar
  // lo que ya está al día, porque el plan no trae contenido de las entradas sin cambios.
  useEffect(() => {
    if (!entry || entry.id in disk) return;
    if (!(entry.wholeFile || entry.after === null || entry.op === "conflict")) return;
    // De un conflicto, el núcleo lee solo lo de Reins aunque el archivo sea compartido.
    const read = entry.op === "conflict" ? api.compareTarget(entry.id).then((c) => c.current) : api.browsePreview(entry.path, "").then((p) => p.text);
    read
      .then((text) => setDisk((d) => ({ ...d, [entry.id]: text })))
      .catch(() => setDisk((d) => ({ ...d, [entry.id]: null })));
  }, [entry, disk]);

  return { entries, current, setCurrent, entry, disk: entry ? disk[entry.id] : undefined };
}
