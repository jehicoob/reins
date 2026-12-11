// Presentación de los resultados de importación, compartida por Perfiles y Biblioteca.

import { Alert } from "../components";
import type { BundleImport, ImportReport } from "../types";

/** Resumen de una importación de skills o plugin. */
export function ImportSummary({ report }: { report: ImportReport }) {
  const quarantined = report.quarantined.length;
  return (
    <div className="report">
      {report.installed.length > 0 && <p>Instaladas: {report.installed.join(", ")}.</p>}
      {quarantined > 0 && (
        <p>
          En cuarentena: {quarantined}. Revísalas en «Biblioteca» antes de que se puedan usar.
        </p>
      )}
      {report.agents_added.length > 0 && <p>Subagentes añadidos al perfil: {report.agents_added.join(", ")}.</p>}
      {report.mcp_added.length > 0 && <p>Servidores MCP añadidos al perfil: {report.mcp_added.join(", ")}.</p>}
      {report.skipped.map((s) => (
        <p key={s.name + s.reason}>
          Omitida «{s.name}»: {s.reason}.
        </p>
      ))}
      {report.notes.map((n) => (
        <p key={n} className="muted">
          {n}
        </p>
      ))}
    </div>
  );
}

/** Resultado de importar un paquete `.reins`. */
export function BundleSummary({ result }: { result: BundleImport }) {
  return (
    <Alert tone={result.skills.quarantined.length > 0 ? "warning" : "success"}>
      <strong>
        {result.kind === "policy"
          ? `Política corporativa importada${result.version ? `: versión ${result.version}` : ""}${
              result.previous_version ? ` (antes ${result.previous_version})` : ""
            }.`
          : `Perfil importado (${result.profile_id}). Actívalo para usarlo.`}
      </strong>
      <ImportSummary report={result.skills} />
      {result.missing_env.length > 0 && (
        <p>
          Faltan estas variables de entorno, que Reins nunca guarda: <code>{result.missing_env.join(", ")}</code>.
          Defínelas en tu terminal antes de usar los servidores MCP que las necesitan.
        </p>
      )}
    </Alert>
  );
}
