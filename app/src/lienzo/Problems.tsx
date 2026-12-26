// Problemas y su solución (docs/spec/24-resolucion-de-problemas.md). El núcleo decide qué está
// mal y qué se puede hacer ahora mismo; aquí solo se dibuja, con los mismos textos y acciones en
// «Clientes y avisos», en la pieza y en «Aplicar».

import { useCallback, useEffect, useId, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, errorText, providerName } from "../api";
import { tildePath } from "../components";
import type { Comparison, Problem, ProblemAction, ProblemCheck, VerifyReport } from "../types";
import { Code, compact, lineDiff } from "./Code";
import { Icon } from "./Icon";
import type { IconName } from "./Icon";
import { Menu } from "./Menus";
import { tr } from "../i18n";

/** Ejecuta una acción del núcleo. La lleva el marco: abre pantallas y recarga el estado. */
export type RunAction = (problem: Problem, action: ProblemAction) => void;

const KIND_ICON: Record<Problem["kind"], IconName> = {
  operation: "error",
  drift: "rhomb",
  unmanaged: "rhomb",
  invalid: "error",
  prerequisite: "error",
  conflict: "tri",
  not_loaded: "ring",
  missing_env: "key",
  missing_command: "tri",
  quarantine: "lock",
};

/** Acciones que quitan algo del perfil: se confirman en línea antes de hacerlas. */
const CONFIRM: Partial<Record<ProblemAction["do"], string>> = {
  remove_from_profile: tr("Se quita de este perfil. El catálogo no cambia.", "It is removed from this profile. The catalog does not change."),
  remove_reference: tr("El perfil deja de usar ese archivo de instrucciones.", "The profile stops using that instructions file."),
};

/** Acción principal y, en «⋯», las demás. Sin agente, pedir ayuda queda deshabilitado con su
 * motivo y lo que se hace a mano sigue disponible. */
export function ProblemActions({ problem, actions, run, askBlocked }: { problem: Problem; actions: ProblemAction[]; run: RunAction; askBlocked: string | null }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [asking, setAsking] = useState<ProblemAction | null>(null);
  const reason = useId();
  const [first, ...rest] = actions;
  if (!first) return null;
  const start = (action: ProblemAction) => (CONFIRM[action.do] ? setAsking(action) : run(problem, action));
  const blocked = first.do === "ask" ? askBlocked : null;
  if (asking)
    return (
      <div className="lz-actions" role="group" aria-label={asking.label}>
        <span>{CONFIRM[asking.do]}</span>
        <button type="button" className="lz-btn line" autoFocus onClick={() => setAsking(null)}>
          {tr("Cancelar", "Cancel")}
        </button>
        <button
          type="button"
          className="lz-btn line"
          onClick={() => {
            setAsking(null);
            run(problem, asking);
          }}
        >
          {asking.label}
        </button>
      </div>
    );
  return (
    <div className="lz-actions">
      <button type="button" className="lz-btn line" disabled={!!blocked} aria-describedby={blocked ? reason : undefined} onClick={() => start(first)}>
        {first.label}
      </button>
      {rest.length === 1 && rest[0].do !== "ask" ? (
        <button type="button" className="lz-link" onClick={() => start(rest[0])}>
          {rest[0].label}
        </button>
      ) : (
        rest.length > 0 && (
          <button type="button" className="lz-btn icon" aria-label={tr("Más acciones", "More actions")} aria-haspopup="menu" aria-expanded={!!anchor} onClick={(e) => setAnchor(anchor ? null : e.currentTarget)}>
            <Icon name="dots" size={16} />
          </button>
        )
      )}
      {blocked && (
        <span id={reason} className="lz-hint" style={{ margin: 0 }}>
          {blocked}
        </span>
      )}
      {anchor && (
        <Menu
          anchor={anchor}
          label={tr("Más acciones", "More actions")}
          items={rest.map((a) => ({
            kind: "item" as const,
            label: a.label,
            disabled: a.do === "ask" && !!askBlocked,
            hint: a.do === "ask" && askBlocked ? tr("sin agente", "no agent") : undefined,
            run: () => start(a),
          }))}
          onClose={() => setAnchor(null)}
        />
      )}
    </div>
  );
}

/** Un problema con lo que lo resuelve. */
export function ProblemNote({ problem, run, askBlocked }: { problem: Problem; run: RunAction; askBlocked: string | null }) {
  const tone = problem.level === "error" && problem.kind !== "drift" && problem.kind !== "unmanaged" ? "err" : problem.kind === "quarantine" ? "plain" : "warn";
  return (
    <div className={`lz-note ${tone}`} data-problem={problem.id}>
      <Icon name={problem.level !== "error" && KIND_ICON[problem.kind] === "error" ? "tri" : KIND_ICON[problem.kind]} />
      <div className="grow">
        <span className="lz-prob-text">{problem.message}</span>
        {problem.provider && !problem.message.includes(providerName[problem.provider]) && <span className="lz-muted"> · {providerName[problem.provider]}</span>}
        {problem.note && (
          <p className="lz-hint" style={{ margin: "4px 0 0" }}>
            {problem.corporate && <Icon name="lock" />} {problem.note}
          </p>
        )}
        <ProblemActions problem={problem} actions={problem.actions} run={run} askBlocked={askBlocked} />
      </div>
    </div>
  );
}

/** Todos los problemas: primero los que impiden aplicar. */
export function ProblemList({ problems, run, askBlocked }: { problems: Problem[]; run: RunAction; askBlocked: string | null }) {
  const groups: [string, Problem[]][] = [
    [tr("Impiden aplicar", "Prevent applying"), problems.filter((p) => p.level === "error")],
    [tr("Avisos", "Warnings"), problems.filter((p) => p.level !== "error")],
  ];
  if (problems.length === 0)
    return (
      <div className="lz-note ok plain" role="status">
        <Icon name="check" />
        <div className="grow">{tr("Sin problemas: Reins no detecta nada que resolver.", "No problems: Reins finds nothing to resolve.")}</div>
      </div>
    );
  return (
    <>
      {groups
        .filter(([, list]) => list.length > 0)
        .map(([title, list]) => (
          <div key={title} className="lz-block">
            <h3>
              {title} · {list.length}
            </h3>
            {list.map((p) => (
              <ProblemNote key={p.id} problem={p} run={run} askBlocked={askBlocked} />
            ))}
          </div>
        ))}
    </>
  );
}

const OUTCOME: Record<ProblemCheck["outcome"], { text: string; icon: IconName; tone: string }> = {
  resolved: { text: tr("Resuelto", "Resolved"), icon: "check", tone: "ok plain" },
  needs_apply: { text: tr("Falta aplicar", "Not applied yet"), icon: "ring", tone: "plain" },
  needs_probe: { text: tr("Falta volver a probar", "Needs another test"), icon: "ring", tone: "plain" },
  pending: { text: tr("Sigue pendiente", "Still pending"), icon: "tri", tone: "warn" },
};

/** Si una prueba ya ve la pieza de un problema «no cargado» (`not_loaded:cliente:tipo:nombre`). */
function seenByProbe(id: string, probes: VerifyReport[]): boolean {
  const [, provider, kind, ...name] = id.split(":");
  return probes.some((r) => r.provider === provider && r.items.some((i) => i.kind === kind && i.name === name.join(":") && i.outcome === "verified"));
}

/** Cómo quedó un problema después de guardar: el núcleo lo vuelve a detectar cada vez que
 * cambia la lista de problemas. */
export function ProblemOutcome({
  problem,
  target,
  problems,
  probes,
  run,
  askBlocked,
}: {
  problem: Problem;
  target: string;
  problems: Problem[] | null;
  probes: VerifyReport[];
  run: RunAction;
  askBlocked: string | null;
}) {
  const [check, setCheck] = useState<ProblemCheck | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    api
      .checkProblems(target, [problem.id])
      .then(([c]) => {
        if (!live) return;
        setCheck(c ?? null);
        setError(null);
      })
      .catch((err) => live && setError(errorText(err)));
    return () => {
      live = false;
    };
  }, [problem.id, target, problems]);
  if (error) return <p className="lz-hint">{tr("No se pudo comprobar si se resolvió: ", "Could not check whether it was resolved: ")}{error}</p>;
  if (!check) return null;
  const outcome = check.outcome === "needs_probe" && seenByProbe(problem.id, probes) ? "resolved" : check.outcome;
  const { text, icon, tone } = OUTCOME[outcome];
  return (
    <div className={`lz-note ${tone}`} role="status" style={{ marginTop: 8 }}>
      <Icon name={icon} />
      <div className="grow">
        <b>{text}</b>
        {outcome === "pending" && check.message ? `: ${check.message}` : ""}
        {outcome !== "resolved" && <ProblemActions problem={problem} actions={check.actions} run={run} askBlocked={askBlocked} />}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- comparar un destino

/** Decisiones que cambian de quién es un destino: se toman viendo lo que se compara. */
const DECISIONS = ["take_over", "remove_anyway", "claim", "forget"] as const;
type Decision = (typeof DECISIONS)[number];
const isDecision = (a: ProblemAction): a is ProblemAction & { do: Decision; op: string } => (DECISIONS as readonly string[]).includes(a.do);
const DONE: Record<Decision, string> = {
  take_over: tr("Se sustituirá al aplicar; lo que hay en el disco quedará en el respaldo.", "It will be replaced when you apply; what is on disk will be kept in the backup."),
  remove_anyway: tr("Se quitará al aplicar; lo que hay en el disco quedará en el respaldo.", "It will be removed when you apply; what is on disk will be kept in the backup."),
  claim: tr("Reins lo escribirá al aplicar; lo que había quedará en el respaldo.", "Reins will write it when you apply; what was there will be kept in the backup."),
  forget: tr("Reins ya no lo gestiona. El archivo no ha cambiado.", "Reins no longer manages it. The file has not changed."),
};

/** Cajón que enseña lo que hay en el cliente y lo que escribiría Reins, y donde se decide. La
 * decisión viaja con la huella de lo mostrado: si el archivo cambió, no se hace nada. */
export function CompareDrawer({
  problem,
  back,
  run,
  askBlocked,
  onDone,
  onClose,
}: {
  problem: Problem;
  back?: { label: string; run: () => void } | null;
  run: RunAction;
  askBlocked: string | null;
  onDone: (message: string) => void;
  onClose: () => void;
}) {
  const title = useRef<HTMLElement>(null);
  const op = problem.id.slice(problem.id.indexOf(":") + 1);
  const [seen, setSeen] = useState<Comparison | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => api.compareTarget(op).then(setSeen), [op]);
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
    setSeen(null);
    setError(null);
    load().catch((err) => setError(errorText(err)));
  }, [load]);

  async function decide(action: ProblemAction & { do: Decision; op: string }) {
    if (!seen) return;
    setBusy(true);
    setError(null);
    try {
      if (action.do === "forget") await api.forgetManaged(action.op);
      else if (action.do === "claim") await api.claimUnmanaged(action.op, seen.sha256);
      else await api.takeOver(action.op, seen.sha256);
      onDone(DONE[action.do]);
    } catch (err) {
      // Cambió mientras se comparaba: se enseña lo de ahora y se decide de nuevo.
      setError(errorText(err));
      await load().catch(() => undefined);
    } finally {
      setBusy(false);
    }
  }

  const decisions = problem.actions.filter(isDecision);
  const others = problem.actions.filter((a) => !isDecision(a) && a.do !== "compare" && a.do !== "reveal");
  const lines = seen ? (seen.reins === null ? seen.current.split("\n").map((text) => ({ text, op: " " as const })) : compact(lineDiff(seen.current, seen.reins), 6)) : null;
  let body: ReactNode = <p className="lz-hint">{tr("Leyendo el archivo…", "Reading the file…")}</p>;
  if (seen && lines)
    body = (
      <>
        <div className="lz-d-cap">
          <span>{seen.label}</span>
          <span>{seen.reins === null ? tr("Así está en el disco. Reins ya no lo declara.", "This is what is on disk. Reins no longer declares it.") : tr("− lo que hay ahora en el disco · + lo que escribe Reins", "− what is on disk now · + what Reins writes")}</span>
        </div>
        <Code lines={lines} label={tr(`${seen.label} en ${providerName[seen.provider]}`, `${seen.label} in ${providerName[seen.provider]}`)} />
      </>
    );
  else if (error) body = null;

  return (
    <section className="lz-panel lz-drawer" aria-label={tr("Comparar con el disco", "Compare with the disk")} onKeyDown={(e) => e.key === "Escape" && !e.defaultPrevented && onClose()}>
      <div className="lz-d-head">
        {back && (
          <button type="button" className="lz-back" onClick={back.run}>
            <Icon name="chev" /> {back.label}
          </button>
        )}
        <div className="t">
          <b ref={title} tabIndex={-1}>
            {tr("Comparar con el disco", "Compare with the disk")}
          </b>
          {seen && (
            <span className="lz-mono" title={seen.path}>
              {tildePath(seen.path)}
            </span>
          )}
        </div>
        {seen && (
          <button type="button" className="lz-btn" onClick={() => api.revealPath(seen.path).catch((err) => setError(errorText(err)))}>
            {tr("Mostrar en Finder", "Show in Finder")}
          </button>
        )}
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar la comparación", "Close the comparison")} onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-d-view lz-compare">
        <p style={{ margin: "0 0 8px" }}>{problem.message}</p>
        {problem.note && <p className="lz-hint" style={{ margin: "0 0 10px" }}>{problem.note}</p>}
        {error && (
          <div className="lz-note err" role="alert">
            <Icon name="error" />
            <div className="grow">{error}</div>
          </div>
        )}
        {body}
      </div>
      <div className="lz-pf lz-compare-foot">
        {decisions.map((a, i) => (
          <button key={a.do} type="button" className={i === 0 ? "lz-btn primary" : "lz-btn line"} disabled={!seen || busy} onClick={() => void decide(a)}>
            {a.label}
          </button>
        ))}
        {others.map((a) => (
          <button key={a.label} type="button" className="lz-link" disabled={busy || (a.do === "ask" && !!askBlocked)} title={a.do === "ask" ? askBlocked ?? undefined : undefined} onClick={() => run(problem, a)}>
            {a.label}
          </button>
        ))}
        <span className="lz-hint">
          {tr("Decidir no escribe en el cliente: se hace al aplicar, con respaldo.", "Deciding does not write to the client: that happens when you apply, with a backup.")}
        </span>
      </div>
    </section>
  );
}
