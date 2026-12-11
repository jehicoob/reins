// Ajustes de seguridad para importar skills y plugins (la política corporativa puede fijar
// cualquier campo; esos campos aparecen bloqueados) y el comando de terminal `reins` que trae
// la app (spec 22).

import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, Section, SelectField, TextField } from "../components";
import type { CliStatus, Provider, SecurityDetail, SecurityLevel, SecurityPolicy } from "../types";

type Feedback = { tone: "success" | "danger"; text: string } | null;

export function Settings({ agents }: { agents: Provider[] }) {
  return (
    <>
      <SecuritySettings agents={agents} />
      <TerminalCommand />
    </>
  );
}

/** Ajustes › «Comando de terminal»: instala o quita el `reins` incluido en la app. */
function TerminalCommand() {
  const [status, setStatus] = useState<CliStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .cliStatus()
      .then(setStatus)
      .catch((err) => setError(errorText(err)));
  }, []);

  const run = async (action: () => Promise<CliStatus>) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await action());
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const windows = status?.method === "user_path";
  return (
    <Section
      title="Comando de terminal"
      actions={
        status &&
        (status.installed ? (
          <button type="button" disabled={busy} onClick={() => run(api.uninstallCli)}>
            Quitar el comando
          </button>
        ) : (
          <button type="button" className="primary" disabled={busy || !status.bundled || !!status.conflict} onClick={() => run(api.installCli)}>
            Instalar el comando <code>reins</code>
          </button>
        ))
      }
    >
      <p className="lead">
        Reins trae su propio <code>reins</code> y se actualiza con la app.{" "}
        {windows ? (
          <>Instalarlo añade la carpeta de la app al PATH de tu usuario.</>
        ) : (
          <>
            Instalarlo crea el enlace <code>~/.local/bin/reins</code> al binario de la app.
          </>
        )}{" "}
        Nada cambia hasta que lo pulses.
      </p>
      {!status && !error && <Busy label="Comprobando el comando…" />}
      {status && (
        <p className="hint">
          {status.installed ? (
            <>
              <Badge tone="success">instalado</Badge> {windows ? "En el PATH de tu usuario: " : "Enlace: "}
              <code>{status.location}</code>
            </>
          ) : (
            <>
              <Badge>sin instalar</Badge> {status.bundled ? <>Binario incluido: <code>{status.binary}</code></> : null}
            </>
          )}
        </p>
      )}
      {status && !status.bundled && !status.installed && (
        <Alert tone="info">Esta copia de Reins no incluye el comando (compilación local). Las versiones publicadas lo traen dentro de la app.</Alert>
      )}
      {status?.conflict && <Alert tone="warning">{status.conflict}</Alert>}
      {status?.note && <Alert tone={status.on_path ? "info" : "warning"}>{status.note}</Alert>}
      {error && <Alert tone="danger">{error}</Alert>}
    </Section>
  );
}

function SecuritySettings({ agents }: { agents: Provider[] }) {
  const [detail, setDetail] = useState<SecurityDetail | null>(null);
  const [draft, setDraft] = useState<SecurityPolicy>({});
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);

  const load = () =>
    api
      .getSecurity()
      .then((d) => {
        setDetail(d);
        setDraft(d.user);
      })
      .catch((err) => setError(errorText(err)));
  useEffect(() => {
    load();
  }, []);

  if (error) return <Alert tone="danger">No se pudieron leer los ajustes: {error}</Alert>;
  if (!detail) return <Busy label="Leyendo ajustes…" />;

  const eff = detail.effective;
  const locked = (field: string) => eff.locked.includes(field);
  const note = (field: string) => (locked(field) ? "fijado por la política" : undefined);
  /** Valor mostrado: el efectivo si está bloqueado; si no, el del usuario o el efectivo por defecto. */
  const shown = <K extends keyof SecurityPolicy>(field: K, effective: SecurityPolicy[K]) =>
    locked(field) ? effective : draft[field] ?? effective;
  const bool = (v: boolean | null | undefined) => (v ? "true" : "false");

  return (
    <Section
      title="Seguridad al importar"
      actions={
        <button
          type="button"
          className="primary"
          onClick={async () => {
            setFeedback(null);
            try {
              await api.setSecurity(draft);
              setFeedback({ tone: "success", text: "Ajustes guardados." });
              load();
            } catch (err) {
              setFeedback({ tone: "danger", text: errorText(err) });
            }
          }}
        >
          Guardar
        </button>
      }
    >
      <p className="lead">
        Se aplican a todo lo que importes: skills, plugins y paquetes. Las reglas críticas (ejecutables, credenciales, comandos
        destructivos, código ofuscado e instrucciones que manipulan al agente) bloquean siempre.
      </p>
      <div className="grid-2">
        <SelectField<SecurityLevel>
          label="Nivel de exigencia"
          note={note("level")}
          disabled={locked("level")}
          value={shown("level", eff.level) as SecurityLevel}
          options={[
            { value: "strict", label: "Estricto: lo dudoso se bloquea" },
            { value: "standard", label: "Estándar: lo dudoso va a cuarentena" },
            { value: "permissive", label: "Permisivo: lo dudoso solo se informa" },
          ]}
          onChange={(level) => setDraft({ ...draft, level })}
        />
        <SelectField
          label="Scripts"
          note={note("allow_scripts")}
          disabled={locked("allow_scripts")}
          value={bool(shown("allow_scripts", eff.allow_scripts))}
          options={[
            { value: "false", label: "Revisar antes de instalar" },
            { value: "true", label: "Permitir sin revisión" },
          ]}
          onChange={(v) => setDraft({ ...draft, allow_scripts: v === "true" })}
        />
        <SelectField
          label="Llamadas de red"
          note={note("allow_network")}
          disabled={locked("allow_network")}
          value={bool(shown("allow_network", eff.allow_network))}
          options={[
            { value: "false", label: "Revisar antes de instalar" },
            { value: "true", label: "Permitir sin revisión" },
          ]}
          onChange={(v) => setDraft({ ...draft, allow_network: v === "true" })}
        />
        <SelectField
          label="Revisión con agente"
          note={note("agent_review")}
          disabled={locked("agent_review")}
          value={bool(shown("agent_review", eff.agent_review))}
          options={[
            { value: "false", label: "Desactivada" },
            { value: "true", label: "Revisar cada importación" },
          ]}
          onChange={(v) => setDraft({ ...draft, agent_review: v === "true" })}
        />
        <SelectField
          label="Agente revisor"
          note={note("reviewer")}
          disabled={locked("reviewer") || agents.length === 0}
          value={(shown("reviewer", eff.reviewer) ?? "") as string}
          options={[
            { value: "", label: "El último usado" },
            ...agents.map((p) => ({ value: p, label: p === "claude" ? "Claude Code" : "Codex" })),
          ]}
          onChange={(v) => setDraft({ ...draft, reviewer: (v || null) as Provider | null })}
        />
      </div>
      <TextField
        label="Dominios permitidos (separados por comas)"
        hint={locked("allowed_domains") ? "Fijado por la política corporativa." : "Los scripts pueden conectarse a estos dominios sin revisión."}
        value={(shown("allowed_domains", eff.allowed_domains) ?? []).join(", ")}
        onChange={(v) =>
          !locked("allowed_domains") &&
          setDraft({ ...draft, allowed_domains: v.split(",").map((d) => d.trim().toLowerCase()).filter(Boolean) })
        }
      />
      {eff.locked.length > 0 && (
        <p className="hint">
          <Badge tone="accent">política</Badge> La política corporativa fija: {eff.locked.join(", ")}.
        </p>
      )}
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
    </Section>
  );
}
