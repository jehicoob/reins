// Variables de entorno: qué necesita la configuración, si están definidas y dónde se guardan.
// Los valores nunca se muestran: solo se escriben.

import { open } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, ConfirmButton, Empty, Section, tildePath } from "../components";
import type { EnvRequirement, EnvStatus } from "../types";
import { tr } from "../i18n";

type Feedback = { tone: "success" | "danger"; text: string } | null;

function stateOf(r: EnvRequirement) {
  if (r.in_store || r.in_environment) return <Badge tone="success">{tr("definida", "defined")}</Badge>;
  if (r.required) return <Badge tone="danger">{tr("falta", "missing")}</Badge>;
  return <Badge>{tr("opcional", "optional")}</Badge>;
}

export function Variables({ focus = null, onChanged }: { /** Variable que se va a definir. */ focus?: string | null; onChanged: () => void }) {
  const [status, setStatus] = useState<EnvStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [editing, setEditing] = useState<string | null>(focus);
  const [value, setValue] = useState("");
  const [showOptional, setShowOptional] = useState(false);

  const load = useCallback(() => {
    api
      .envStatus()
      .then((s) => {
        setStatus(s);
        setError(null);
      })
      .catch((err) => setError(errorText(err)));
  }, []);
  useEffect(load, [load]);

  async function run(action: () => Promise<void>, text: string) {
    setFeedback(null);
    try {
      await action();
      setFeedback({ tone: "success", text });
      setEditing(null);
      setValue("");
      load();
      onChanged();
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    }
  }

  if (error) return <Alert tone="danger">{tr("No se pudieron leer las variables: ", "Could not read the variables: ")}{error}</Alert>;
  if (!status) return <Busy label={tr("Leyendo variables…", "Reading variables…")} />;

  const important = status.requirements.filter((r) => r.name === focus || r.required || r.in_store || r.in_environment);
  const optional = status.requirements.filter((r) => !important.includes(r));
  const visible = showOptional ? status.requirements : important;

  return (
    <>
      <Section
        title={tr("Almacén de valores", "Value store")}
        actions={
          <button
            type="button"
            onClick={async () => {
              const file = await open({ multiple: false, directory: false });
              if (typeof file === "string") run(() => api.envUseFile(file), tr(`Ahora se usa ${file}.`, `Now using ${file}.`));
            }}
          >
            {tr("Usar otro archivo…", "Use another file…")}
          </button>
        }
      >
        <p>
          {tr("Los valores se guardan en ", "Values are stored in ")}<code>{tildePath(status.store)}</code>
          {!status.store_exists && tr(" (se creará al guardar el primero)", " (it will be created when you save the first one)")}{tr(", con permisos 0600. Los perfiles solo guardan nombres.", ", with permissions 0600. Profiles only store names.")}
        </p>
        {status.store_problem && <Alert tone="danger">{status.store_problem}</Alert>}
        {status.loaded_by_shell ? (
          <p className="hint">{tr("Tu shell ya carga este archivo: Claude Code y Codex reciben las variables al abrirlos desde la terminal.", "Your shell already loads this file: Claude Code and Codex get the variables when you open them from the terminal.")}</p>
        ) : (
          <Alert tone="warning">
            {tr("Tu shell no carga este archivo, así que Claude Code y Codex no verán las variables. Añade esta línea a", "Your shell does not load this file, so Claude Code and Codex will not see the variables. Add this line to")}{" "}
            <code>~/.zprofile</code>:
            <pre>{status.shell_snippet}</pre>
            <button type="button" onClick={() => navigator.clipboard?.writeText(status.shell_snippet)}>
              {tr("Copiar línea", "Copy line")}
            </button>
          </Alert>
        )}
        <p className="hint">{tr("Las aplicaciones abiertas desde el Dock no heredan las variables de la shell.", "Apps opened from the Dock do not inherit the shell's variables.")}</p>
      </Section>

      <Section
        title={tr("Variables necesarias", "Required variables")}
        actions={
          optional.length > 0 && (
            <button type="button" className="text-button" onClick={() => setShowOptional((v) => !v)}>
              {showOptional ? tr("Ocultar opcionales", "Hide optional ones") : tr(`Mostrar ${optional.length} opcionales`, `Show ${optional.length} optional`)}
            </button>
          )
        }
      >
        <p className="lead">
          {tr("Las piden los servidores MCP, las declaran las capas o aparecen en las skills (estas últimas son orientativas).", "MCP servers ask for them, the layers declare them or they appear in skills (these last ones are only a guide).")}
        </p>
        {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
        {visible.length === 0 ? (
          <Empty>{tr("Ninguna variable necesaria.", "No required variables.")}</Empty>
        ) : (
          <ul className="rows">
            {visible.map((r) => (
              <li key={r.name} className="row">
                {stateOf(r)}
                <div className="row-body">
                  <div className="row-title">
                    <code>{r.name}</code>
                    {r.pattern && <span className="muted">{tr(" · patrón", " · pattern")}</span>}
                    {r.origin === "corporate" && <span className="muted">{tr(" · declarada por la política", " · declared by the policy")}</span>}
                  </div>
                  {r.description && <p>{r.description}</p>}
                  {r.used_by.length > 0 && <p className="meta">{tr("La usa: ", "Used by: ")}{r.used_by.join(", ")}</p>}
                  {r.pattern && (
                    <p className="hint">{tr("Un patrón se cumple con cualquier variable que encaje, por ejemplo uno por perfil.", "A pattern is met by any variable that matches it, for example one per profile.")}</p>
                  )}
                  {!r.pattern &&
                    (editing === r.name ? (
                      <form
                        className="inline-form"
                        onSubmit={(e) => {
                          e.preventDefault();
                          run(() => api.envSet(r.name, value), tr(`${r.name} guardada.`, `${r.name} saved.`));
                        }}
                      >
                        <div className="field">
                          <label htmlFor={`v-${r.name}`}>{tr("Valor de ", "Value of ")}{r.name}</label>
                          <input
                            id={`v-${r.name}`}
                            type="password"
                            autoComplete="off"
                            value={value}
                            onChange={(e) => setValue(e.target.value)}
                            autoFocus
                          />
                        </div>
                        <button type="button" onClick={() => setEditing(null)}>
                          {tr("Cancelar", "Cancel")}
                        </button>
                        <button type="submit" className="primary" disabled={!value}>
                          {tr("Guardar", "Save")}
                        </button>
                      </form>
                    ) : (
                      <div className="row-actions">
                        <button
                          type="button"
                          onClick={() => {
                            setEditing(r.name);
                            setValue("");
                          }}
                        >
                          {r.in_store ? tr("Cambiar valor", "Change value") : tr("Definir", "Define")}
                        </button>
                        {r.in_store && (
                          <ConfirmButton
                            label={tr("Quitar del almacén", "Remove from the store")}
                            confirmLabel={tr("Quitar valor", "Remove value")}
                            detail={tr("El valor se borra y no se puede recuperar.", "The value is deleted and cannot be recovered.")}
                            onConfirm={() => run(() => api.envUnset(r.name), tr(`${r.name} quitada.`, `${r.name} removed.`))}
                          />
                        )}
                      </div>
                    ))}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>

      {status.commands.length > 0 && (
        <Section title={tr("Programas necesarios", "Required programs")}>
          <p className="lead">
            {tr("Los ejecutan los servidores MCP y los hooks, o aparecen en las skills (estos últimos son orientativos).", "MCP servers and hooks run them, or they appear in skills (these last ones are only a guide).")}
          </p>
          <ul className="rows">
            {status.commands.map((c) => (
              <li key={c.name} className="row">
                <Badge tone={c.path ? "success" : c.required ? "danger" : "warning"}>{c.path ? tr("instalado", "installed") : tr("no está", "not found")}</Badge>
                <div className="row-body">
                  <div className="row-title">
                    <code>{c.name}</code>
                  </div>
                  <p className="meta">{tr("Lo usa: ", "Used by: ")}{c.used_by.join(", ")}</p>
                </div>
              </li>
            ))}
          </ul>
        </Section>
      )}

      {status.unused.length > 0 && (
        <Section title={tr(`En el almacén sin uso (${status.unused.length})`, `In the store and unused (${status.unused.length})`)}>
          <p className="lead">{tr("Ningún MCP, capa ni skill las referencia. Puede que las usen herramientas externas.", "No MCP server, layer or skill refers to them. External tools may use them.")}</p>
          <ul className="chips">
            {status.unused.map((n) => (
              <li key={n}>
                <code>{n}</code>
              </li>
            ))}
          </ul>
        </Section>
      )}
    </>
  );
}
