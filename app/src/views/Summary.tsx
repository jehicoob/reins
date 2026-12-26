// Resumen: providers detectados y configuración activa.

import { providerName } from "../api";
import { Badge, Section, count } from "../components";
import type { View } from "../App";
import type { Status } from "../types";
import { tr } from "../i18n";

export function Summary({
  status,
  onRefresh,
  refreshing,
  onNavigate,
}: {
  status: Status;
  onRefresh: () => void;
  refreshing: boolean;
  onNavigate: (view: View) => void;
}) {
  const effective = status.effective;
  const declared =
    effective.agents.length + effective.mcp.length + effective.skills.length + effective.instructions.length;

  return (
    <>
      <Section
        title="Providers"
        actions={
          <button type="button" onClick={onRefresh} disabled={refreshing}>
            {refreshing ? tr("Detectando…", "Detecting…") : tr("Volver a detectar", "Detect again")}
          </button>
        }
      >
        <ul className="rows">
          {status.detections.map((d) => {
            const detected = d.binary !== null || d.config_dir_exists;
            const target = status.providers.includes(d.provider);
            return (
              <li key={d.provider} className="row">
                <Badge tone={detected ? "success" : "neutral"}>{detected ? tr("detectado", "detected") : tr("no detectado", "not detected")}</Badge>
                <div className="row-body">
                  <div className="row-title">
                    {providerName[d.provider]}
                    {target && <span className="muted">{tr(" · destino", " · target")}</span>}
                  </div>
                  <dl className="facts">
                    <dt>{tr("Binario", "Binary")}</dt>
                    <dd>{d.binary ? <code>{d.binary}</code> : tr("no está en el PATH", "not in the PATH")}</dd>
                    <dt>{tr("Versión", "Version")}</dt>
                    <dd>{d.version ?? tr("sin respuesta", "no response")}</dd>
                    <dt>{tr("Configuración", "Configuration")}</dt>
                    <dd>
                      <code>{d.config_dir}</code>
                      {!d.config_dir_exists && <span className="muted">{tr(" (no existe)", " (does not exist)")}</span>}
                    </dd>
                  </dl>
                </div>
              </li>
            );
          })}
        </ul>
      </Section>

      <Section title={tr("Configuración activa", "Active configuration")}>
        <dl className="facts wide">
          <dt>{tr("Perfil activo", "Active profile")}</dt>
          <dd>
            {status.active_profile ? (
              <>
                {status.active_profile[1]} <span className="muted">· {status.active_profile[0]}</span>
              </>
            ) : (
              <>
                {tr("Ninguno.", "None.")}{" "}
                <button type="button" className="text-button" onClick={() => onNavigate("adopt")}>
                  {tr("Adopta tu configuración actual", "Adopt your current configuration")}
                </button>{" "}
                {tr("o", "or")}{" "}
                <button type="button" className="text-button" onClick={() => onNavigate("profiles")}>
                  {tr("crea un perfil", "create a profile")}
                </button>
              </>
            )}
          </dd>
          <dt>{tr("Política corporativa", "Corporate policy")}</dt>
          <dd>{status.policy ?? <span className="muted">{tr("ninguna", "none")}</span>}</dd>
          <dt>{tr("Declarado", "Declared")}</dt>
          <dd>
            {declared === 0
              ? tr("nada todavía", "nothing yet")
              : tr(`${count(effective.agents.length, "subagente", "subagentes")}, ${count(
                  effective.mcp.length,
                  "servidor MCP",
                  "servidores MCP",
                )} y ${count(effective.skills.length, "skill", "skills")}${
                  effective.overrides.length
                    ? `; ${count(effective.overrides.length, "valor personal anulado", "valores personales anulados")}`
                    : ""
                }`, `${count(effective.agents.length, "subagent", "subagents")}, ${count(effective.mcp.length, "MCP server", "MCP servers")} and ${count(effective.skills.length, "skill", "skills")}${effective.overrides.length ? `; ${count(effective.overrides.length, "personal value overridden", "personal values overridden")}` : ""}`)}
          </dd>
          <dt>{tr("Biblioteca", "Library")}</dt>
          <dd>
            {count(status.library.skills, "skill", "skills")}
            {status.library.quarantine > 0 && (
              <>
                {" · "}
                <button type="button" className="text-button" onClick={() => onNavigate("library")}>
                  {count(status.library.quarantine, tr("pendiente en cuarentena", "waiting in quarantine"), tr("pendientes en cuarentena", "waiting in quarantine"))}
                </button>
              </>
            )}
          </dd>
          <dt>Variables</dt>
          <dd>
            {status.env.missing.length === 0 ? (
              tr("todas las necesarias están definidas", "all the required ones are defined")
            ) : (
              <button type="button" className="text-button" onClick={() => onNavigate("variables")}>
                {count(status.env.missing.length, tr("variable sin definir", "undefined variable"), tr("variables sin definir", "undefined variables"))}: {status.env.missing.join(", ")}
              </button>
            )}
            {!status.env.loaded_by_shell && tr(" · la shell no carga el almacén", " · the shell does not load the store")}
          </dd>
          <dt>{tr("Seguridad", "Security")}</dt>
          <dd>
            {tr("nivel ", "level ")}{status.security.level === "strict" ? tr("estricto", "strict") : status.security.level === "standard" ? tr("estándar", "standard") : tr("permisivo", "permissive")}
            {status.security.agent_review ? tr(" · revisión con agente", " · agent review") : ""}
            {status.security.locked.length > 0 ? tr(" · parte fijada por la política", " · partly set by the policy") : ""}
          </dd>
        </dl>
      </Section>

    </>
  );
}
