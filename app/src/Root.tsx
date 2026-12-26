// Raíz de la interfaz: elige el entorno (docs/spec/21-windows-y-wsl.md, «Entornos») y monta
// `App` para él. Cambiar de entorno vuelve a montar `App` entera (`key`), de modo que el
// lienzo, los perfiles, el catálogo y el plan se leen de nuevo desde el entorno elegido.
//
// Antes de usar una distribución de WSL por primera vez en la sesión, la prepara (instala o
// actualiza el CLI de Reins dentro de ella) y lo enseña: «Preparando Ubuntu…».

import { useCallback, useEffect, useState } from "react";
import { App } from "./App";
import { api, errorText } from "./api";
import { currentEnv, envApi, setCurrentEnv, shortLabel } from "./env";
import type { Environment } from "./env";
import { EnvSwitch } from "./lienzo/EnvSwitch";
import { lang, tr } from "./i18n";

type Phase = { kind: "ready" } | { kind: "preparing"; env: Environment } | { kind: "error"; env: Environment; message: string };

/** Entorno de reserva si la lista no llega (sin puente, siempre existe `local`). */
const LOCAL: Environment = { id: "local", label: tr("Este equipo", "This computer"), kind: "local", usable: true, ready: true, error: null };

/** Tema guardado, aplicado antes de montar `App` (que después lo gestiona). */
function applyStoredTheme() {
  let pref = "system";
  try {
    pref = JSON.parse(localStorage.getItem("reins.theme") ?? '"system"') as string;
  } catch {
    // Sin almacenamiento: el del sistema.
  }
  const dark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.theme = pref === "light" || pref === "dark" ? pref : dark ? "dark" : "light";
}

export function Root() {
  const [environments, setEnvironments] = useState<Environment[] | null>(null);
  const [active, setActive] = useState(currentEnv());
  const [phase, setPhase] = useState<Phase>({ kind: "ready" });
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(applyStoredTheme, []);

  /** Pasa a `env`; si es una distribución sin preparar, antes instala o actualiza el CLI. */
  const enter = useCallback(async (env: Environment) => {
    setNotice(null);
    if (env.kind === "wsl" && !env.ready) {
      setPhase({ kind: "preparing", env });
      try {
        await envApi.prepare(env.id);
      } catch (err) {
        setEnvironments((list) => list?.map((e) => (e.id === env.id ? { ...e, error: errorText(err) } : e)) ?? list);
        setPhase({ kind: "error", env, message: errorText(err) });
        return;
      }
      setEnvironments((list) => list?.map((e) => (e.id === env.id ? { ...e, ready: true, error: null } : e)) ?? list);
    }
    setCurrentEnv(env.id);
    // Los mensajes del núcleo de la distribución salen en el idioma de la ventana.
    if (env.kind === "wsl") {
      await api
        .getLanguage()
        .then((choice) => (choice.effective === lang() ? null : api.setLanguage(lang())))
        .catch(() => null);
    }
    setActive(env.id);
    setPhase({ kind: "ready" });
  }, []);

  useEffect(() => {
    envApi
      .list()
      .catch(() => [LOCAL])
      .then((list) => {
        setEnvironments(list);
        const saved = list.find((e) => e.id === currentEnv() && e.usable);
        if (!saved && currentEnv() !== "local") setNotice(tr(`${currentEnv().replace(/^wsl:/, "")} (WSL) ya no está disponible: se abre ${list[0].label}.`, `${currentEnv().replace(/^wsl:/, "")} (WSL) is no longer available: opening ${list[0].label}.`));
        void enter(saved ?? list[0]);
      });
  }, [enter]);

  const choose = useCallback(
    (id: string) => {
      const env = environments?.find((e) => e.id === id);
      if (env) void enter(env);
    },
    [environments, enter],
  );

  if (!environments) return null;
  if (phase.kind === "ready") {
    return <App key={active} environments={environments} env={active} onSwitchEnv={choose} envNotice={notice} />;
  }

  // Preparando o con error: un marco mínimo con el selector, para poder volver.
  const back = environments.find((e) => e.id === active && e.id !== phase.env.id) ?? environments.find((e) => e.kind === "local") ?? LOCAL;
  const name = shortLabel(phase.env);
  return (
    <div className="lz">
      <header className="lz-top">
        <div className="lz-top-left">
          <span className="lz-brand">Reins</span>
          <EnvSwitch environments={environments} current={phase.env.id} onChoose={choose} />
        </div>
      </header>
      {phase.kind === "preparing" ? (
        <div className="lz-center" role="status">
          <h2>{tr("Preparando ", "Preparing ")}{name}…</h2>
          <p>{tr("Reins instala su CLI dentro de la distribución. Solo ocurre la primera vez y después de cada actualización.", "Reins installs its CLI inside the distribution. This only happens the first time and after each update.")}</p>
        </div>
      ) : (
        <div className="lz-center" role="alert">
          <h2>{tr("No se pudo preparar ", "Could not prepare ")}{name}</h2>
          <p className="lz-env-error">{phase.message}</p>
          <div className="lz-actions">
            <button type="button" className="lz-btn primary" onClick={() => void enter({ ...phase.env, ready: false })}>
              {tr("Reintentar", "Try again")}
            </button>
            <button type="button" className="lz-btn line" onClick={() => void enter(back)}>
              {tr("Volver a ", "Back to ")}{back.label}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
