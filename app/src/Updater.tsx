// Actualizaciones de la app (docs/spec/22-distribucion-y-actualizaciones.md, «En la app»).
//
// `useUpdater` comprueba en silencio al abrir y cada 12 horas con el plugin oficial de Tauri:
// sin conexión o con error nunca molesta; solo «Buscar actualizaciones» (menú «⋯») enseña el
// resultado. `UpdateNotice` es el aviso discreto de la barra superior y la hoja con la versión,
// las notas y «Actualizar y reiniciar». El plugin solo instala paquetes firmados con la clave
// pública de `tauri.conf.json`; la interfaz no verifica nada por su cuenta.

import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { check } from "@tauri-apps/plugin-updater";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { errorText } from "./api";
import { Sheet } from "./lienzo/Sheet";
import { Markdown } from "./views/LazyMarkdown";
import { lang, tr } from "./i18n";

/** Intervalo entre comprobaciones silenciosas con la app abierta. */
const EVERY = 12 * 60 * 60 * 1000;
/** Espera tras abrir la app: la primera comprobación no compite con la carga inicial. */
const FIRST_CHECK = 4000;

/**
 * Estados del actualizador. «Bloqueado» no es un estado propio: es «disponible» o «listo»
 * mientras el momento no es seguro (lo decide quien usa el aviso, ver `blocker`).
 */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current"; version: string }
  | { kind: "available"; update: Update }
  | { kind: "downloading"; update: Update; received: number; total: number | null }
  | { kind: "ready"; update: Update }
  | { kind: "error"; message: string; update: Update | null };

/** Resultado de una comprobación pedida a mano, para el aviso de la ventana. */
export type CheckOutcome = { kind: "current"; version: string } | { kind: "available"; version: string } | { kind: "error"; message: string };

export interface Updater {
  state: UpdateState;
  /** Comprobación pedida desde el menú: devuelve el resultado para enseñarlo. */
  checkNow: () => Promise<CheckOutcome>;
  /** Descarga e instala la versión disponible; después reinicia si `blocker` lo permite. */
  install: (blocker: () => string | null) => Promise<void>;
  /** Reinicia la app con la versión ya instalada. */
  restart: () => Promise<void>;
  /** La hoja de la actualización está abierta. */
  open: boolean;
  setOpen: (open: boolean) => void;
}

/** Texto del error del plugin, con una pista cuando es la firma o la red. */
export function updateErrorText(error: unknown): string {
  const text = errorText(error);
  if (/signature|minisign|base64|pubkey|public key/i.test(text)) return tr(`La firma de la actualización no es válida: no se ha instalado nada (${text}).`, `The update's signature is not valid: nothing was installed (${text}).`);
  if (/network|connect|dns|timed? ?out|request|status/i.test(text)) return tr(`No se pudo consultar el servidor de versiones: ${text}`, `Could not reach the version server: ${text}`);
  return text;
}

/** Porcentaje descargado, o `null` si el servidor no dijo el tamaño. */
export function percent(received: number, total: number | null): number | null {
  if (!total || total <= 0) return null;
  return Math.min(100, Math.round((received / total) * 100));
}

/** Fecha de publicación legible. El plugin la da como `2026-12-03 10:00:00.0 +00:00:00`. */
export function releaseDate(raw: string | undefined): string | null {
  const day = raw?.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!day) return null;
  const date = new Date(Date.UTC(Number(day[1]), Number(day[2]) - 1, Number(day[3])));
  return Number.isNaN(date.getTime()) ? null : date.toLocaleDateString(lang(), { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
}

export function useUpdater(): Updater {
  const [state, setState] = useState<UpdateState>({ kind: "idle" });
  const [open, setOpen] = useState(false);
  const stateRef = useRef(state);
  stateRef.current = state;

  /** Comprueba; `silent` no toca el estado visible si falla o no hay nada. */
  const run = useCallback(async (silent: boolean): Promise<CheckOutcome> => {
    const busy = stateRef.current.kind;
    // Durante la descarga o con la versión ya instalada no se vuelve a comprobar.
    if (busy === "downloading" || busy === "ready" || busy === "checking") {
      const s = stateRef.current;
      if (s.kind === "downloading" || s.kind === "ready") return { kind: "available", version: s.update.version };
      return { kind: "error", message: tr("Ya se está comprobando.", "Already checking.") };
    }
    if (!silent) setState({ kind: "checking" });
    try {
      const update = await check({ timeout: 30000 });
      const previous = stateRef.current;
      if (previous.kind === "available" || previous.kind === "error") previous.update?.close().catch(() => {});
      if (update) {
        setState({ kind: "available", update });
        return { kind: "available", version: update.version };
      }
      const version = await getVersion().catch(() => "");
      setState({ kind: "current", version });
      return { kind: "current", version };
    } catch (error) {
      const message = updateErrorText(error);
      if (!silent) {
        setState({ kind: "error", message, update: null });
      }
      // En silencio (sin conexión o sin servidor) nunca molesta: se conserva lo que hubiera.
      return { kind: "error", message };
    }
  }, []);

  useEffect(() => {
    const first = window.setTimeout(() => void run(true), FIRST_CHECK);
    const every = window.setInterval(() => void run(true), EVERY);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(every);
    };
  }, [run]);

  const restart = useCallback(async () => {
    try {
      await relaunch();
    } catch (error) {
      const s = stateRef.current;
      setState({ kind: "error", message: tr(`No se pudo reiniciar: ${errorText(error)}. Cierra y abre Reins a mano.`, `Could not restart: ${errorText(error)}. Close and open Reins yourself.`), update: s.kind === "ready" ? s.update : null });
    }
  }, []);

  const install = useCallback(
    async (blocker: () => string | null) => {
      const s = stateRef.current;
      const update = s.kind === "available" ? s.update : s.kind === "error" ? s.update : null;
      if (!update || blocker()) return;
      setState({ kind: "downloading", update, received: 0, total: null });
      try {
        let received = 0;
        let total: number | null = null;
        await update.download((event: DownloadEvent) => {
          if (event.event === "Started") total = event.data.contentLength ?? null;
          if (event.event === "Progress") received += event.data.chunkLength;
          setState({ kind: "downloading", update, received, total });
        });
        // En Windows, `install` lanza el instalador y cierra la app; en macOS y Linux sustituye
        // la app y hay que reiniciar.
        await update.install();
        setState({ kind: "ready", update });
        // Si mientras tanto el momento dejó de ser seguro, espera a que la persona reinicie.
        if (!blocker()) await restart();
      } catch (error) {
        setState({ kind: "error", message: updateErrorText(error), update });
      }
    },
    [restart],
  );

  return { state, checkNow: () => run(false), install, restart, open, setOpen };
}

interface NoticeProps {
  updater: Updater;
  /** Motivo por el que ahora no se puede instalar (se aplica, hay cambios, un agente…), o null. */
  blocker: () => string | null;
}

/** Aviso de la barra superior y hoja de la actualización. */
export function UpdateNotice({ updater, blocker }: NoticeProps) {
  const { state, open, setOpen } = updater;
  const [reason, setReason] = useState<string | null>(null);

  // El motivo puede cambiar sin que la app se vuelva a pintar (cambios sin guardar en una
  // pieza): se reevalúa cada segundo mientras la hoja está abierta.
  useEffect(() => {
    if (!open) return;
    const tick = () => setReason(blocker());
    tick();
    const t = window.setInterval(tick, 1000);
    return () => window.clearInterval(t);
  }, [open, blocker]);

  const update = state.kind === "available" || state.kind === "downloading" || state.kind === "ready" ? state.update : state.kind === "error" ? state.update : null;
  if (!update) return null;

  const progress = state.kind === "downloading" ? percent(state.received, state.total) : null;
  const label =
    state.kind === "downloading"
      ? tr(`Descargando Reins ${update.version}${progress !== null ? ` · ${progress} %` : "…"}`, `Downloading Reins ${update.version}${progress !== null ? ` · ${progress}%` : "…"}`)
      : state.kind === "ready"
        ? tr("Reiniciar para actualizar", "Restart to update")
        : state.kind === "error"
          ? `Reins ${update.version}: error`
          : tr(`Reins ${update.version} disponible`, `Reins ${update.version} available`);
  // Ventana estrecha: el mismo aviso, más corto (el nombre accesible sigue siendo el largo).
  const short = state.kind === "downloading" ? (progress !== null ? tr(`${progress} %`, `${progress}%`) : "…") : state.kind === "ready" ? tr("Reiniciar", "Restart") : state.kind === "error" ? "Error" : `Reins ${update.version}`;
  const dateText = releaseDate(update.date);

  return (
    <>
      <button type="button" className={state.kind === "error" ? "lz-btn lz-update err" : "lz-btn lz-update"} onClick={() => setOpen(true)} aria-haspopup="dialog" aria-label={label} title={label}>
        <span className="dot" aria-hidden="true" />
        <span className="long">{label}</span>
        <span className="short">{short}</span>
      </button>
      {open && (
        <Sheet title={`Reins ${update.version}`} meta={tr(`ahora tienes la ${update.currentVersion}`, `you have ${update.currentVersion} now`)} onClose={() => setOpen(false)}>
          <div className="lz-update-sheet">
            {dateText && <p className="lz-muted">{tr("Publicada el ", "Published on ")}{dateText}.</p>}
            <div className="notes">{update.body?.trim() ? <Markdown text={update.body} /> : <p className="lz-muted">{tr("Esta versión no trae notas.", "This version has no release notes.")}</p>}</div>
            {state.kind === "downloading" && (
              <div className="progress" role="status">
                <progress max={100} value={progress ?? undefined} aria-label={tr("Descarga de la actualización", "Update download")} />
                <span>{progress !== null ? tr(`Descargando… ${progress} %`, `Downloading… ${progress}%`) : tr("Descargando…", "Downloading…")}</span>
              </div>
            )}
            {state.kind === "ready" && (
              <p role="status" className="state">
                {reason ? tr("Actualización instalada. Reinicia cuando termines.", "Update installed. Restart when you're done.") : tr("Actualización instalada. Reiniciando…", "Update installed. Restarting…")}
              </p>
            )}
            {state.kind === "error" && (
              <p role="alert" className="state err">
                {state.message}
              </p>
            )}
            {reason && state.kind !== "downloading" && (
              <p id="lz-update-reason" className="state warn">
                {reason}
              </p>
            )}
            <div className="lz-sheet-foot lz-update-foot">
              <button type="button" className="lz-btn" onClick={() => setOpen(false)}>
                {tr("Más tarde", "Later")}
              </button>
              {state.kind === "ready" ? (
                <button type="button" className="lz-btn primary" disabled={!!reason} aria-describedby={reason ? "lz-update-reason" : undefined} onClick={() => void updater.restart()}>
                  {tr("Reiniciar ahora", "Restart now")}
                </button>
              ) : (
                <button
                  type="button"
                  className="lz-btn primary"
                  disabled={!!reason || state.kind === "downloading"}
                  aria-describedby={reason ? "lz-update-reason" : undefined}
                  onClick={() => void updater.install(blocker)}
                >
                  {state.kind === "error" ? tr("Reintentar", "Try again") : state.kind === "downloading" ? tr("Actualizando…", "Updating…") : tr("Actualizar y reiniciar", "Update and restart")}
                </button>
              )}
            </div>
          </div>
        </Sheet>
      )}
    </>
  );
}
