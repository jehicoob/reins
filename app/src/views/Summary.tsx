// Resumen: providers detectados y validación general.

import { providerName } from "../api";
import { Badge, Findings, Section, count } from "../components";
import type { View } from "../App";
import type { Status } from "../types";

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
            {refreshing ? "Detectando…" : "Volver a detectar"}
          </button>
        }
      >
        <ul className="rows">
          {status.detections.map((d) => {
            const detected = d.binary !== null || d.config_dir_exists;
            const target = status.providers.includes(d.provider);
            return (
              <li key={d.provider} className="row">
                <Badge tone={detected ? "success" : "neutral"}>{detected ? "detectado" : "no detectado"}</Badge>
                <div className="row-body">
                  <div className="row-title">
                    {providerName[d.provider]}
                    {target && <span className="muted"> · destino</span>}
                  </div>
                  <dl className="facts">
                    <dt>Binario</dt>
                    <dd>{d.binary ? <code>{d.binary}</code> : "no está en el PATH"}</dd>
                    <dt>Versión</dt>
                    <dd>{d.version ?? "sin respuesta"}</dd>
                    <dt>Configuración</dt>
                    <dd>
                      <code>{d.config_dir}</code>
                      {!d.config_dir_exists && <span className="muted"> (no existe)</span>}
                    </dd>
                  </dl>
                </div>
              </li>
            );
          })}
        </ul>
      </Section>

      <Section title="Configuración activa">
        <dl className="facts wide">
          <dt>Perfil activo</dt>
          <dd>
            {status.active_profile ? (
              <>
                {status.active_profile[1]} <span className="muted">· {status.active_profile[0]}</span>
              </>
            ) : (
              <>
                Ninguno.{" "}
                <button type="button" className="text-button" onClick={() => onNavigate("adopt")}>
                  Adopta tu configuración actual
                </button>{" "}
                o{" "}
                <button type="button" className="text-button" onClick={() => onNavigate("profiles")}>
                  crea un perfil
                </button>
              </>
            )}
          </dd>
          <dt>Política corporativa</dt>
          <dd>{status.policy ?? <span className="muted">ninguna</span>}</dd>
          <dt>Declarado</dt>
          <dd>
            {declared === 0
              ? "nada todavía"
              : `${count(effective.agents.length, "subagente", "subagentes")}, ${count(
                  effective.mcp.length,
                  "servidor MCP",
                  "servidores MCP",
                )} y ${count(effective.skills.length, "skill", "skills")}${
                  effective.overrides.length
                    ? `; ${count(effective.overrides.length, "valor personal anulado", "valores personales anulados")}`
                    : ""
                }`}
          </dd>
          <dt>Biblioteca</dt>
          <dd>
            {count(status.library.skills, "skill", "skills")}
            {status.library.quarantine > 0 && (
              <>
                {" · "}
                <button type="button" className="text-button" onClick={() => onNavigate("library")}>
                  {count(status.library.quarantine, "pendiente en cuarentena", "pendientes en cuarentena")}
                </button>
              </>
            )}
          </dd>
          <dt>Variables</dt>
          <dd>
            {status.env.missing.length === 0 ? (
              "todas las necesarias están definidas"
            ) : (
              <button type="button" className="text-button" onClick={() => onNavigate("variables")}>
                {count(status.env.missing.length, "variable sin definir", "variables sin definir")}: {status.env.missing.join(", ")}
              </button>
            )}
            {!status.env.loaded_by_shell && " · la shell no carga el almacén"}
          </dd>
          <dt>Seguridad</dt>
          <dd>
            nivel {status.security.level === "strict" ? "estricto" : status.security.level === "standard" ? "estándar" : "permisivo"}
            {status.security.agent_review ? " · revisión con agente" : ""}
            {status.security.locked.length > 0 ? " · parte fijada por la política" : ""}
          </dd>
        </dl>
      </Section>

      <Section title="Validación">
        <Findings findings={status.findings} />
      </Section>
    </>
  );
}
