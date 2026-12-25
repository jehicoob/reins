// Adopción: leer la configuración existente de Claude Code y Codex, decidir a qué capa va
// cada elemento y que Reins pase a gestionarlo sin reescribir nada.

import { useEffect, useMemo, useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Busy, Empty, Section, TextField, count } from "../components";
import { Code, compact, lineDiff } from "../lienzo/Code";
import type { AdoptReport, Comparison, DiscoveredItem, Destination, Discovery, ItemKind } from "../types";

const kindLabel: Record<ItemKind, string> = {
  mcp: "Servidores MCP",
  agent: "Subagentes",
  skill: "Skills",
  hook: "Hooks",
  instructions: "Instrucciones",
  orchestrator: "Modelo del orquestador",
  envfile: "Archivo de variables",
};
const order: ItemKind[] = ["orchestrator", "instructions", "envfile", "mcp", "agent", "skill", "hook"];
const destinationLabel: Record<Destination, string> = {
  personal: "Perfil personal",
  corporate: "Política corporativa",
  ignore: "No adoptar",
};

/** Llega desde un problema (spec 24, 4.3): solo se adopta ese elemento. `op` es el destino, para
 * enseñar lo que ya declara Reins con ese nombre. */
export function Adopt({ focus = null, onDone }: { focus?: { item: string; op: string } | null; onDone: () => void }) {
  const [prefix, setPrefix] = useState("");
  const [policyName, setPolicyName] = useState("");
  const [discovery, setDiscovery] = useState<Discovery | null>(null);
  const [decisions, setDecisions] = useState<Record<string, Destination>>({});
  const [running, setRunning] = useState<"discover" | "adopt" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<AdoptReport | null>(null);

  const [both, setBoth] = useState<Comparison | null>(null);
  const [all, setAll] = useState(focus === null);
  const single = focus && discovery ? discovery.items.find((i) => i.id === focus.item) ?? null : null;

  useEffect(() => {
    if (!focus) return;
    void find();
    // Si no se puede leer, la adopción sigue siendo posible: solo falta la comparación.
    api.compareTarget(focus.op).then(setBoth).catch(() => setBoth(null));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function find() {
    setRunning("discover");
    setError(null);
    setReport(null);
    try {
      const result = await api.discover(prefix.trim() || null);
      setDiscovery(result);
      setDecisions(Object.fromEntries(result.items.map((i) => [i.id, focus && i.id !== focus.item ? "ignore" : focus && i.suggested === "ignore" ? "personal" : i.suggested])));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(null);
    }
  }

  async function adopt() {
    setRunning("adopt");
    setError(null);
    try {
      setReport(
        await api.adopt({
          decisions,
          corporate_prefix: prefix.trim() || null,
          policy_name: policyName.trim() || null,
        }),
      );
      onDone();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(null);
    }
  }

  const groups = useMemo(() => {
    const byKind = new Map<ItemKind, DiscoveredItem[]>();
    for (const item of discovery?.items ?? []) byKind.set(item.kind, [...(byKind.get(item.kind) ?? []), item]);
    return order.filter((k) => byKind.has(k)).map((k) => [k, byKind.get(k) ?? []] as const);
  }, [discovery]);

  const totals = Object.values(decisions).reduce(
    (acc, d) => ({ ...acc, [d]: (acc[d] ?? 0) + 1 }),
    {} as Partial<Record<Destination, number>>,
  );

  return (
    <>
      {focus && single && (
        <Section title={`Usar ${single.name} tal como está`}>
          <p className="lead">
            Solo se adopta este elemento. Si tu perfil ya tiene una pieza con ese nombre, la de tu catálogo se reemplaza por la que ya existe en el
            cliente. El archivo del cliente no se toca.
          </p>
          {both && both.reins !== null && (
            <>
              <p className="meta">− la pieza de Reins, que se reemplaza · + la que ya existe</p>
              <Code lines={compact(lineDiff(both.reins, both.current), 6)} label={`Comparación de ${single.name}`} />
            </>
          )}
          {!all && (
            <div className="row-actions">
              <button type="button" className="primary" disabled={running !== null} onClick={adopt}>
                {running === "adopt" ? "Adoptando…" : "Usar la que ya existe"}
              </button>
              <button type="button" className="text-button" onClick={() => setAll(true)}>
                Ver todo lo que se puede adoptar
              </button>
            </div>
          )}
        </Section>
      )}
      {focus && discovery && !single && <Alert tone="warning">Ese elemento ya no está en el cliente. Vuelve a comprobar los avisos.</Alert>}
      {!all && error && <Alert tone="danger">{error}</Alert>}
      {!all && running === "discover" && <Busy label="Leyendo Claude Code y Codex…" />}
      {all && (
        <Section title="Qué buscar">
          <p className="lead">
            Reins lee lo que ya tienen Claude Code y Codex y lo guarda en tu perfil personal o en la política corporativa. Lo
            adoptado pasa a estar gestionado sin reescribirse; lo que marques como «No adoptar» queda exactamente como está.
          </p>
          <div className="grid-2">
            <TextField
              label="Prefijo corporativo (opcional)"
              placeholder="acme-"
              hint="Los elementos cuyo nombre empiece así se proponen para la política corporativa."
              value={prefix}
              onChange={setPrefix}
            />
            <TextField
              label="Nombre de la política (si hay que crearla)"
              placeholder="Acme"
              value={policyName}
              onChange={setPolicyName}
            />
          </div>
          <div className="row-actions">
            <button type="button" className="primary" onClick={find} disabled={running !== null}>
              {running === "discover" ? "Buscando…" : discovery ? "Volver a buscar" : "Buscar configuración"}
            </button>
          </div>
          {running === "discover" && <Busy label="Leyendo Claude Code y Codex…" />}
          {error && <Alert tone="danger">{error}</Alert>}
          {report && (
            <Alert tone="success">
              <strong>Adopción completada.</strong>
              <div className="report">
                <p>
                  {count(report.personal.length, "elemento", "elementos")} en el perfil personal
                  {report.corporate.length > 0 && `, ${count(report.corporate.length, "elemento", "elementos")} en la política`}.
                </p>
                <p>
                  Reins gestiona ahora {count(report.owned, "destino instalado", "destinos instalados")} sin haberlos modificado. Revisa
                  «Cambios»: lo adoptado debería aparecer sin cambios.
                </p>
                {report.notes.map((n) => (
                  <p key={n} className="muted">
                    {n}
                  </p>
                ))}
              </div>
            </Alert>
          )}
        </Section>
      )}

      {all && discovery && discovery.items.length === 0 && (
        <Section title="Resultado">
          <Empty>No hay nada que adoptar: Claude Code y Codex no tienen configuración de usuario.</Empty>
        </Section>
      )}

      {(all ? groups : []).map(([kind, items]) => (
        <Section
          key={kind}
          title={`${kindLabel[kind]} (${items.length})`}
          actions={
            items.length > 3 && (
              <label className="field inline">
                <span>Todos a</span>
                <select
                  value=""
                  onChange={(e) => {
                    const dest = e.target.value as Destination;
                    if (dest) setDecisions((d) => ({ ...d, ...Object.fromEntries(items.map((i) => [i.id, dest])) }));
                  }}
                >
                  <option value="">Elegir…</option>
                  <option value="personal">{destinationLabel.personal}</option>
                  <option value="corporate">{destinationLabel.corporate}</option>
                  <option value="ignore">{destinationLabel.ignore}</option>
                </select>
              </label>
            )
          }
        >
          <ul className="rows">
            {items.map((item) => (
              <li key={item.id} className="row adopt-row">
                <select
                  aria-label={`Destino de ${item.name}`}
                  value={decisions[item.id] ?? item.suggested}
                  onChange={(e) => setDecisions((d) => ({ ...d, [item.id]: e.target.value as Destination }))}
                >
                  <option value="personal">{destinationLabel.personal}</option>
                  <option value="corporate">{destinationLabel.corporate}</option>
                  <option value="ignore">{destinationLabel.ignore}</option>
                </select>
                <div className="row-body">
                  <div className="row-title">
                    {item.name}
                    {item.providers.length > 0 && (
                      <span className="muted"> · {item.providers.map((p) => providerName[p]).join(" + ")}</span>
                    )}
                  </div>
                  <code className="meta">{item.summary}</code>
                  {item.env.length > 0 && (
                    <p className="meta">
                      Variables: <code>{item.env.join(", ")}</code>
                    </p>
                  )}
                  {item.notes.map((n) => (
                    <p key={n} className="hint">
                      {n}
                    </p>
                  ))}
                </div>
              </li>
            ))}
          </ul>
        </Section>
      ))}

      {all && discovery && discovery.items.length > 0 && (
        <Section title="Confirmar">
          <p>
            {count(totals.personal ?? 0, "elemento", "elementos")} al perfil personal ·{" "}
            {count(totals.corporate ?? 0, "elemento", "elementos")} a la política · {count(totals.ignore ?? 0, "elemento", "elementos")} sin
            adoptar. Solo se escriben los archivos de Reins: Claude Code y Codex no cambian hasta que apliques en «Cambios».
          </p>
          <div className="row-actions">
            <button type="button" className="primary" onClick={adopt} disabled={running !== null}>
              {running === "adopt" ? "Adoptando…" : "Adoptar"}
            </button>
          </div>
        </Section>
      )}
    </>
  );
}
