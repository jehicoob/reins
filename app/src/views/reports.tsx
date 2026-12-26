// Presentación de los resultados de importación, compartida por Perfiles y Biblioteca.

import { Alert, Badge, type Tone } from "../components";
import type { BundleImport, FindingGroup, ImportReport, PartDetail, Provenance, ScanFinding, Severity } from "../types";
import { tr } from "../i18n";

const severityLabel: Record<Severity, string> = { block: tr("Bloquea", "Blocks"), review: tr("Revisar", "Review"), info: "Info" };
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
  return tr(` · ${group.lines.length === 1 ? "línea" : "líneas"} ${shown}${rest > 0 ? ` y ${rest} más` : ""}`, ` · ${group.lines.length === 1 ? "line" : "lines"} ${shown}${rest > 0 ? ` and ${rest} more` : ""}`);
}

/** Hallazgos agrupados, con sus líneas. */
export function FindingGroups({ groups }: { groups: FindingGroup[] }) {
  return (
    <ul className="findings">
      {groups.map((g, i) => (
        <li key={i}>
          <Badge tone={g.accepted ? "neutral" : severityTone[g.severity]}>
            {g.accepted ? tr("Ya aceptado", "Already accepted") : severityLabel[g.severity]}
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
    p.license ? tr(`Licencia ${p.license}`, `License ${p.license}`) : tr("Sin licencia conocida", "No known license"),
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
      {report.installed.length > 0 && <p>{tr("Instaladas: ", "Installed: ")}{report.installed.join(", ")}.</p>}
      {quarantined > 0 && (
        <p>
          {tr("En cuarentena: ", "In quarantine: ")}{quarantined}{tr(". Revísalas en «Biblioteca» antes de que se puedan usar.", ". Review them in “Library” before they can be used.")}
        </p>
      )}
      {report.agents_added.length > 0 && <p>{tr("Subagentes añadidos al perfil: ", "Subagents added to the profile: ")}{report.agents_added.join(", ")}.</p>}
      {report.mcp_added.length > 0 && <p>{tr("Servidores MCP añadidos al perfil: ", "MCP servers added to the profile: ")}{report.mcp_added.join(", ")}.</p>}
      {report.skipped.map((s) => (
        <p key={s.name + s.reason}>
          {tr("Omitida «", "Skipped “")}{s.name}{tr("»", "”")}: {s.reason}.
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
          ? tr(`Política corporativa importada${result.version ? `: versión ${result.version}` : ""}${
              result.previous_version ? ` (antes ${result.previous_version})` : ""
            }.`, `Corporate policy imported${result.version ? `: version ${result.version}` : ""}${result.previous_version ? ` (previously ${result.previous_version})` : ""}.`)
          : tr(`Perfil importado (${result.profile_id}). Actívalo para usarlo.`, `Profile imported (${result.profile_id}). Activate it to use it.`)}
      </strong>
      <ImportSummary report={result.skills} />
      {result.missing_env.length > 0 && (
        <p>
          {tr("Faltan estas variables de entorno, que Reins nunca guarda: ", "These environment variables, which Reins never stores, are missing: ")}<code>{result.missing_env.join(", ")}</code>{tr(". Defínelas en tu terminal antes de usar los servidores MCP que las necesitan.", ". Define them in your terminal before using the MCP servers that need them.")}
        </p>
      )}
    </Alert>
  );
}
