// Presentación de los resultados de importación, compartida por Perfiles y Biblioteca.

import { Alert, Badge, type Tone } from "../components";
import type { BundleImport, FindingGroup, ImportReport, PartDetail, Provenance, ScanFinding, Severity } from "../types";

const severityLabel: Record<Severity, string> = { block: "Bloquea", review: "Revisar", info: "Info" };
const severityTone: Record<Severity, Tone> = { block: "danger", review: "warning", info: "neutral" };

/** Agrupa hallazgos por regla y archivo, igual que `scan::group` en el núcleo. */
export function groupFindings(findings: ScanFinding[]): FindingGroup[] {
  const groups = new Map<string, FindingGroup>();
  for (const f of findings) {
    const accepted = f.accepted ?? false;
    const key = [f.rule, f.file, f.severity, accepted].join("|");
    const group = groups.get(key) ?? { ...f, accepted, lines: [], count: 0, excerpts: [] };
    group.count += 1;
    if (f.excerpt && group.excerpts.length < 5 && !group.excerpts.includes(f.excerpt)) group.excerpts.push(f.excerpt);
    if (f.line !== null) group.lines.push(f.line);
    groups.set(key, group);
  }
  return [...groups.values()];
}

/** `línea 3` o `líneas 3, 8, 12 y 5 más`. */
function linesText(group: FindingGroup): string {
  if (group.lines.length === 0) return "";
  const shown = group.lines.slice(0, 5).join(", ");
  const rest = group.lines.length - 5;
  return ` · ${group.lines.length === 1 ? "línea" : "líneas"} ${shown}${rest > 0 ? ` y ${rest} más` : ""}`;
}

/** Hallazgos agrupados, con sus líneas. */
export function FindingGroups({ groups }: { groups: FindingGroup[] }) {
  return (
    <ul className="findings">
      {groups.map((g, i) => (
        <li key={i}>
          <Badge tone={g.accepted ? "neutral" : severityTone[g.severity]}>
            {g.accepted ? "Ya aceptado" : severityLabel[g.severity]}
          </Badge>
          <span>
            <code>{g.file}</code>
            <span className="muted">{linesText(g)}</span> {g.message}
            {g.excerpts.length > 0 && (
              <span className="excerpts">
                {g.excerpts.map((e) => (
                  <code key={e}>{e}</code>
                ))}
              </span>
            )}
          </span>
        </li>
      ))}
    </ul>
  );
}

/** Qué ejecuta, a dónde se conecta y qué puede hacer cada pieza de un plugin. */
export function PartDetails({ details }: { details: PartDetail[] }) {
  if (details.length === 0) return null;
  return (
    <ul className="part-details">
      {details.map((d) => (
        <li key={`${d.kind}/${d.name}`}>
          <strong>
            {d.kind} {d.name}
          </strong>
          {d.lines.map((line) => (
            <code key={line}>{line}</code>
          ))}
        </li>
      ))}
    </ul>
  );
}

/** Licencia, plugin y versión de una skill en una línea. */
export function provenanceText(p: Provenance): string {
  return [
    p.license ? `Licencia ${p.license}` : "Sin licencia conocida",
    p.plugin && `plugin ${p.plugin}`,
    p.origin?.commit && `${p.origin.owner}/${p.origin.repo}@${p.origin.commit.slice(0, 7)}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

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
      <PartDetails details={report.details} />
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
