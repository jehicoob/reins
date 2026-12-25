// Variables de entorno: qué necesita la configuración, si están definidas y dónde se guardan.
// Los valores nunca se muestran: solo se escriben.

import { open } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, ConfirmButton, Empty, Section, tildePath } from "../components";
import type { EnvRequirement, EnvStatus } from "../types";

type Feedback = { tone: "success" | "danger"; text: string } | null;

function stateOf(r: EnvRequirement) {
  if (r.in_store || r.in_environment) return <Badge tone="success">definida</Badge>;
  if (r.required) return <Badge tone="danger">falta</Badge>;
  return <Badge>opcional</Badge>;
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

  if (error) return <Alert tone="danger">No se pudieron leer las variables: {error}</Alert>;
  if (!status) return <Busy label="Leyendo variables…" />;

  const important = status.requirements.filter((r) => r.name === focus || r.required || r.in_store || r.in_environment);
  const optional = status.requirements.filter((r) => !important.includes(r));
  const visible = showOptional ? status.requirements : important;

  return (
    <>
      <Section
        title="Almacén de valores"
        actions={
          <button
            type="button"
            onClick={async () => {
              const file = await open({ multiple: false, directory: false });
              if (typeof file === "string") run(() => api.envUseFile(file), `Ahora se usa ${file}.`);
            }}
          >
            Usar otro archivo…
          </button>
        }
      >
        <p>
          Los valores se guardan en <code>{tildePath(status.store)}</code>
          {!status.store_exists && " (se creará al guardar el primero)"}, con permisos 0600. Los perfiles solo guardan nombres.
        </p>
        {status.store_problem && <Alert tone="danger">{status.store_problem}</Alert>}
        {status.loaded_by_shell ? (
          <p className="hint">Tu shell ya carga este archivo: Claude Code y Codex reciben las variables al abrirlos desde la terminal.</p>
        ) : (
          <Alert tone="warning">
            Tu shell no carga este archivo, así que Claude Code y Codex no verán las variables. Añade esta línea a{" "}
            <code>~/.zprofile</code>:
            <pre>{status.shell_snippet}</pre>
            <button type="button" onClick={() => navigator.clipboard?.writeText(status.shell_snippet)}>
              Copiar línea
            </button>
          </Alert>
        )}
        <p className="hint">Las aplicaciones abiertas desde el Dock no heredan las variables de la shell.</p>
      </Section>

      <Section
        title="Variables necesarias"
        actions={
          optional.length > 0 && (
            <button type="button" className="text-button" onClick={() => setShowOptional((v) => !v)}>
              {showOptional ? "Ocultar opcionales" : `Mostrar ${optional.length} opcionales`}
            </button>
          )
        }
      >
        <p className="lead">
          Las piden los servidores MCP, las declaran las capas o aparecen en las skills (estas últimas son orientativas).
        </p>
        {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
        {visible.length === 0 ? (
          <Empty>Ninguna variable necesaria.</Empty>
        ) : (
          <ul className="rows">
            {visible.map((r) => (
              <li key={r.name} className="row">
                {stateOf(r)}
                <div className="row-body">
                  <div className="row-title">
                    <code>{r.name}</code>
                    {r.pattern && <span className="muted"> · patrón</span>}
                    {r.origin === "corporate" && <span className="muted"> · declarada por la política</span>}
                  </div>
                  {r.description && <p>{r.description}</p>}
                  {r.used_by.length > 0 && <p className="meta">La usa: {r.used_by.join(", ")}</p>}
                  {r.pattern && (
                    <p className="hint">Un patrón se cumple con cualquier variable que encaje, por ejemplo uno por perfil.</p>
                  )}
                  {!r.pattern &&
                    (editing === r.name ? (
                      <form
                        className="inline-form"
                        onSubmit={(e) => {
                          e.preventDefault();
                          run(() => api.envSet(r.name, value), `${r.name} guardada.`);
                        }}
                      >
                        <div className="field">
                          <label htmlFor={`v-${r.name}`}>Valor de {r.name}</label>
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
                          Cancelar
                        </button>
                        <button type="submit" className="primary" disabled={!value}>
                          Guardar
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
                          {r.in_store ? "Cambiar valor" : "Definir"}
                        </button>
                        {r.in_store && (
                          <ConfirmButton
                            label="Quitar del almacén"
                            confirmLabel="Quitar valor"
                            detail="El valor se borra y no se puede recuperar."
                            onConfirm={() => run(() => api.envUnset(r.name), `${r.name} quitada.`)}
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
        <Section title="Programas necesarios">
          <p className="lead">
            Los ejecutan los servidores MCP y los hooks, o aparecen en las skills (estos últimos son orientativos).
          </p>
          <ul className="rows">
            {status.commands.map((c) => (
              <li key={c.name} className="row">
                <Badge tone={c.path ? "success" : c.required ? "danger" : "warning"}>{c.path ? "instalado" : "no está"}</Badge>
                <div className="row-body">
                  <div className="row-title">
                    <code>{c.name}</code>
                  </div>
                  <p className="meta">Lo usa: {c.used_by.join(", ")}</p>
                </div>
              </li>
            ))}
          </ul>
        </Section>
      )}

      {status.unused.length > 0 && (
        <Section title={`En el almacén sin uso (${status.unused.length})`}>
          <p className="lead">Ningún MCP, capa ni skill las referencia. Puede que las usen herramientas externas.</p>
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
