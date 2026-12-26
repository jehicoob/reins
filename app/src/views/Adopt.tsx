// Adopción: leer la configuración existente de Claude Code y Codex, decidir a qué capa va
// cada elemento y que Reins pase a gestionarlo sin reescribir nada.

import { useEffect, useMemo, useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Busy, Empty, Section, TextField, count } from "../components";
import { Code, compact, lineDiff } from "../lienzo/Code";
import type { AdoptReport, Comparison, DiscoveredItem, Destination, Discovery, ItemKind } from "../types";
import { tr } from "../i18n";

const kindLabel: Record<ItemKind, string> = {
  mcp: tr("Servidores MCP", "MCP servers"),
  agent: tr("Subagentes", "Subagents"),
  skill: "Skills",
  hook: "Hooks",
  instructions: tr("Instrucciones", "Instructions"),
  orchestrator: tr("Modelo del orquestador", "Orchestrator model"),
  envfile: tr("Archivo de variables", "Variables file"),
};
const order: ItemKind[] = ["orchestrator", "instructions", "envfile", "mcp", "agent", "skill", "hook"];
const destinationLabel: Record<Destination, string> = {
  personal: tr("Perfil personal", "Personal profile"),
  corporate: tr("Política corporativa", "Corporate policy"),
  ignore: tr("No adoptar", "Do not adopt"),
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
        <Section title={tr(`Usar ${single.name} tal como está`, `Use ${single.name} as it is`)}>
          <p className="lead">
            {tr("Solo se adopta este elemento. Si tu perfil ya tiene una pieza con ese nombre, la de tu catálogo se reemplaza por la que ya existe en el cliente. El archivo del cliente no se toca.", "Only this item is adopted. If your profile already has a piece with that name, the one in your catalog is replaced by the one that already exists in the client. The client's file is not touched.")}
          </p>
          {both && both.reins !== null && (
            <>
              <p className="meta">{tr("− la pieza de Reins, que se reemplaza · + la que ya existe", "− the Reins piece, which is replaced · + the one that already exists")}</p>
              <Code lines={compact(lineDiff(both.reins, both.current), 6)} label={tr(`Comparación de ${single.name}`, `Comparison of ${single.name}`)} />
            </>
          )}
          {!all && (
            <div className="row-actions">
              <button type="button" className="primary" disabled={running !== null} onClick={adopt}>
                {running === "adopt" ? tr("Adoptando…", "Adopting…") : tr("Usar la que ya existe", "Use the one that already exists")}
              </button>
              <button type="button" className="text-button" onClick={() => setAll(true)}>
                {tr("Ver todo lo que se puede adoptar", "See everything that can be adopted")}
              </button>
            </div>
          )}
        </Section>
      )}
      {focus && discovery && !single && <Alert tone="warning">{tr("Ese elemento ya no está en el cliente. Vuelve a comprobar los avisos.", "That item is no longer in the client. Check the warnings again.")}</Alert>}
      {!all && error && <Alert tone="danger">{error}</Alert>}
      {!all && running === "discover" && <Busy label={tr("Leyendo Claude Code y Codex…", "Reading Claude Code and Codex…")} />}
      {all && (
        <Section title={tr("Qué buscar", "What to look for")}>
          <p className="lead">
            {tr("Reins lee lo que ya tienen Claude Code y Codex y lo guarda en tu perfil personal o en la política corporativa. Lo adoptado pasa a estar gestionado sin reescribirse; lo que marques como «No adoptar» queda exactamente como está.", "Reins reads what Claude Code and Codex already have and saves it in your personal profile or in the corporate policy. What you adopt becomes managed without being rewritten; what you mark as “Do not adopt” stays exactly as it is.")}
          </p>
          <div className="grid-2">
            <TextField
              label={tr("Prefijo corporativo (opcional)", "Corporate prefix (optional)")}
              placeholder="acme-"
              hint={tr("Los elementos cuyo nombre empiece así se proponen para la política corporativa.", "Items whose name starts with this are proposed for the corporate policy.")}
              value={prefix}
              onChange={setPrefix}
            />
            <TextField
              label={tr("Nombre de la política (si hay que crearla)", "Policy name (if it has to be created)")}
              placeholder="Acme"
              value={policyName}
              onChange={setPolicyName}
            />
          </div>
          <div className="row-actions">
            <button type="button" className="primary" onClick={find} disabled={running !== null}>
              {running === "discover" ? tr("Buscando…", "Searching…") : discovery ? tr("Volver a buscar", "Search again") : tr("Buscar configuración", "Look for configuration")}
            </button>
          </div>
          {running === "discover" && <Busy label={tr("Leyendo Claude Code y Codex…", "Reading Claude Code and Codex…")} />}
          {error && <Alert tone="danger">{error}</Alert>}
          {report && (
            <Alert tone="success">
              <strong>{tr("Adopción completada.", "Adoption complete.")}</strong>
              <div className="report">
                <p>
                  {count(report.personal.length, tr("elemento", "item"), tr("elementos", "items"))}{tr(" en el perfil personal", " in the personal profile")}
                  {report.corporate.length > 0 && tr(`, ${count(report.corporate.length, "elemento", "elementos")} en la política`, `, ${count(report.corporate.length, "item", "items")} in the policy`)}.
                </p>
                <p>
                  {tr("Reins gestiona ahora ", "Reins now manages ")}{count(report.owned, tr("destino instalado", "installed target"), tr("destinos instalados", "installed targets"))}{tr(" sin haberlos modificado. Revisa «Cambios»: lo adoptado debería aparecer sin cambios.", " without having changed them. Review “Changes”: what you adopted should show no changes.")}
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
        <Section title={tr("Resultado", "Result")}>
          <Empty>{tr("No hay nada que adoptar: Claude Code y Codex no tienen configuración de usuario.", "There is nothing to adopt: Claude Code and Codex have no user configuration.")}</Empty>
        </Section>
      )}

      {(all ? groups : []).map(([kind, items]) => (
        <Section
          key={kind}
          title={`${kindLabel[kind]} (${items.length})`}
          actions={
            items.length > 3 && (
              <label className="field inline">
                <span>{tr("Todos a", "All to")}</span>
                <select
                  value=""
                  onChange={(e) => {
                    const dest = e.target.value as Destination;
                    if (dest) setDecisions((d) => ({ ...d, ...Object.fromEntries(items.map((i) => [i.id, dest])) }));
                  }}
                >
                  <option value="">{tr("Elegir…", "Choose…")}</option>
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
                  aria-label={tr(`Destino de ${item.name}`, `Destination of ${item.name}`)}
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
                      {tr("Variables: ", "Variables: ")}<code>{item.env.join(", ")}</code>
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
        <Section title={tr("Confirmar", "Confirm")}>
          <p>
            {count(totals.personal ?? 0, tr("elemento", "item"), tr("elementos", "items"))}{tr(" al perfil personal ·", " to the personal profile ·")}{" "}
            {count(totals.corporate ?? 0, tr("elemento", "item"), tr("elementos", "items"))}{tr(" a la política · ", " to the policy · ")}{count(totals.ignore ?? 0, tr("elemento", "item"), tr("elementos", "items"))}{tr(" sin adoptar. Solo se escriben los archivos de Reins: Claude Code y Codex no cambian hasta que apliques en «Cambios».", " not adopted. Only Reins' files are written: Claude Code and Codex do not change until you apply in “Changes”.")}
          </p>
          <div className="row-actions">
            <button type="button" className="primary" onClick={adopt} disabled={running !== null}>
              {running === "adopt" ? tr("Adoptando…", "Adopting…") : tr("Adoptar", "Adopt")}
            </button>
          </div>
        </Section>
      )}
    </>
  );
}
