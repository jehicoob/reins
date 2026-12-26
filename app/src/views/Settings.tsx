// Ajustes de seguridad para importar skills y plugins (la política corporativa puede fijar
// cualquier campo; esos campos aparecen bloqueados) y el comando de terminal `reins` que trae
// la app (spec 22).

import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, Section, SelectField, TextField } from "../components";
import type { CliStatus, Provider, SecurityDetail, SecurityLevel, SecurityPolicy } from "../types";
import { tr } from "../i18n";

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
      title={tr("Comando de terminal", "Terminal command")}
      actions={
        status &&
        (status.installed ? (
          <button type="button" disabled={busy} onClick={() => run(api.uninstallCli)}>
            {tr("Quitar el comando", "Remove the command")}
          </button>
        ) : (
          <button type="button" className="primary" disabled={busy || !status.bundled || !!status.conflict} onClick={() => run(api.installCli)}>
            {tr("Instalar el comando ", "Install the command ")}<code>reins</code>
          </button>
        ))
      }
    >
      <p className="lead">
        {tr("Reins trae su propio ", "Reins comes with its own ")}<code>reins</code>{tr(" y se actualiza con la app.", " and updates it with the app.")}{" "}
        {windows ? (
          <>{tr("Instalarlo añade la carpeta de la app al PATH de tu usuario.", "Installing it adds the app's folder to your user's PATH.")}</>
        ) : (
          <>
            {tr("Instalarlo crea el enlace ", "Installing it creates the link ")}<code>~/.local/bin/reins</code>{tr(" al binario de la app.", " to the app's binary.")}
          </>
        )}{" "}
        {tr("Nada cambia hasta que lo pulses.", "Nothing changes until you click it.")}
      </p>
      {!status && !error && <Busy label={tr("Comprobando el comando…", "Checking the command…")} />}
      {status && (
        <p className="hint">
          {status.installed ? (
            <>
              <Badge tone="success">{tr("instalado", "installed")}</Badge> {windows ? tr("En el PATH de tu usuario: ", "In your user's PATH: ") : tr("Enlace: ", "Link: ")}
              <code>{status.location}</code>
            </>
          ) : (
            <>
              <Badge>{tr("sin instalar", "not installed")}</Badge> {status.bundled ? <>{tr("Binario incluido: ", "Included binary: ")}<code>{status.binary}</code></> : null}
            </>
          )}
        </p>
      )}
      {status && !status.bundled && !status.installed && (
        <Alert tone="info">{tr("Esta copia de Reins no incluye el comando (compilación local). Las versiones publicadas lo traen dentro de la app.", "This copy of Reins does not include the command (local build). Published versions include it inside the app.")}</Alert>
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

  if (error) return <Alert tone="danger">{tr("No se pudieron leer los ajustes: ", "Could not read the settings: ")}{error}</Alert>;
  if (!detail) return <Busy label={tr("Leyendo ajustes…", "Reading settings…")} />;

  const eff = detail.effective;
  const locked = (field: string) => eff.locked.includes(field);
  const note = (field: string) => (locked(field) ? tr("fijado por la política", "set by the policy") : undefined);
  /** Valor mostrado: el efectivo si está bloqueado; si no, el del usuario o el efectivo por defecto. */
  const shown = <K extends keyof SecurityPolicy>(field: K, effective: SecurityPolicy[K]) =>
    locked(field) ? effective : draft[field] ?? effective;
  const bool = (v: boolean | null | undefined) => (v ? "true" : "false");

  return (
    <Section
      title={tr("Seguridad al importar", "Import security")}
      actions={
        <button
          type="button"
          className="primary"
          onClick={async () => {
            setFeedback(null);
            try {
              await api.setSecurity(draft);
              setFeedback({ tone: "success", text: tr("Ajustes guardados.", "Settings saved.") });
              load();
            } catch (err) {
              setFeedback({ tone: "danger", text: errorText(err) });
            }
          }}
        >
          {tr("Guardar", "Save")}
        </button>
      }
    >
      <p className="lead">
        {tr("Se aplican a todo lo que importes: skills, plugins y paquetes. Las reglas críticas (ejecutables, credenciales, comandos destructivos, código ofuscado e instrucciones que manipulan al agente) bloquean siempre.", "These rules apply to everything you import: skills, plugins and packages. The critical rules (executables, credentials, destructive commands, obfuscated code and instructions that manipulate the agent) always block.")}
      </p>
      <div className="grid-2">
        <SelectField<SecurityLevel>
          label={tr("Nivel de exigencia", "Strictness")}
          note={note("level")}
          disabled={locked("level")}
          value={shown("level", eff.level) as SecurityLevel}
          options={[
            { value: "strict", label: tr("Estricto: lo dudoso se bloquea", "Strict: blocks doubts") },
            { value: "standard", label: tr("Estándar: lo dudoso va a cuarentena", "Standard: quarantines doubts") },
            { value: "permissive", label: tr("Permisivo: lo dudoso solo se informa", "Permissive: reports doubts") },
          ]}
          onChange={(level) => setDraft({ ...draft, level })}
        />
        <SelectField
          label="Scripts"
          note={note("allow_scripts")}
          disabled={locked("allow_scripts")}
          value={bool(shown("allow_scripts", eff.allow_scripts))}
          options={[
            { value: "false", label: tr("Revisar antes de instalar", "Review before installing") },
            { value: "true", label: tr("Permitir sin revisión", "Allow without review") },
          ]}
          onChange={(v) => setDraft({ ...draft, allow_scripts: v === "true" })}
        />
        <SelectField
          label={tr("Llamadas de red", "Network calls")}
          note={note("allow_network")}
          disabled={locked("allow_network")}
          value={bool(shown("allow_network", eff.allow_network))}
          options={[
            { value: "false", label: tr("Revisar antes de instalar", "Review before installing") },
            { value: "true", label: tr("Permitir sin revisión", "Allow without review") },
          ]}
          onChange={(v) => setDraft({ ...draft, allow_network: v === "true" })}
        />
        <SelectField
          label={tr("Revisión con agente", "Agent review")}
          note={note("agent_review")}
          disabled={locked("agent_review")}
          value={bool(shown("agent_review", eff.agent_review))}
          options={[
            { value: "false", label: tr("Desactivada", "Off") },
            { value: "true", label: tr("Revisar cada importación", "Review every import") },
          ]}
          onChange={(v) => setDraft({ ...draft, agent_review: v === "true" })}
        />
        <SelectField
          label={tr("Agente revisor", "Reviewing agent")}
          note={note("reviewer")}
          disabled={locked("reviewer") || agents.length === 0}
          value={(shown("reviewer", eff.reviewer) ?? "") as string}
          options={[
            { value: "", label: tr("El último usado", "The last one used") },
            ...agents.map((p) => ({ value: p, label: p === "claude" ? "Claude Code" : "Codex" })),
          ]}
          onChange={(v) => setDraft({ ...draft, reviewer: (v || null) as Provider | null })}
        />
      </div>
      <TextField
        label={tr("Dominios permitidos (separados por comas)", "Allowed domains (separated by commas)")}
        hint={locked("allowed_domains") ? tr("Fijado por la política corporativa.", "Set by the corporate policy.") : tr("Los scripts pueden conectarse a estos dominios sin revisión.", "Scripts can connect to these domains without review.")}
        value={(shown("allowed_domains", eff.allowed_domains) ?? []).join(", ")}
        onChange={(v) =>
          !locked("allowed_domains") &&
          setDraft({ ...draft, allowed_domains: v.split(",").map((d) => d.trim().toLowerCase()).filter(Boolean) })
        }
      />
      {eff.locked.length > 0 && (
        <p className="hint">
          <Badge tone="accent">{tr("política", "policy")}</Badge>{tr(" La política corporativa fija: ", " The corporate policy sets: ")}{eff.locked.join(", ")}.
        </p>
      )}
      {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
    </Section>
  );
}
