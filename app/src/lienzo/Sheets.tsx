// Hojas que alojan las vistas de gestión existentes con su comportamiento actual
// (shape §2.1): Clientes y avisos, e Historial. Las demás (Perfiles, Editor, Biblioteca,
// Variables, Adopción, Ajustes) se montan directamente con `Sheet` en el marco.

import { useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Busy, Findings, Tabs, count } from "../components";
import type { Problem, Provider, Status, VerifyReport } from "../types";
import { Inventory } from "../views/Inventory";
import { PolicyHistory } from "../views/PolicyHistory";
import { Summary } from "../views/Summary";
import { Icon } from "./Icon";
import { ProblemList } from "./Problems";
import type { RunAction } from "./Problems";
import { Sheet } from "./Sheet";

type HealthTab = "warnings" | "clients" | "inventory";

/** Clientes y avisos: todos los problemas con su solución (spec 24), clientes detectados (con «Probar») e inventario. */
export function HealthSheet({
  status,
  problems,
  onResolve,
  askBlocked,
  refreshing,
  initialTab = "warnings",
  verify,
  onRefresh,
  onProbe,
  onClose,
}: {
  status: Status;
  /** `null` mientras se leen. */
  problems: Problem[] | null;
  onResolve: RunAction;
  askBlocked: string | null;
  refreshing: boolean;
  initialTab?: HealthTab;
  verify: Partial<Record<Provider, VerifyReport>>;
  onRefresh: () => void;
  onProbe: (provider: Provider) => Promise<void>;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<HealthTab>(initialTab);
  const [probing, setProbing] = useState<Provider | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dir, setDir] = useState("");

  // Límites conocidos: no hay nada que resolver.
  const infos = status.findings.filter((f) => f.level === "info");

  async function probe(p: Provider) {
    setProbing(p);
    setError(null);
    try {
      await onProbe(p);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setProbing(null);
    }
  }

  return (
    <Sheet title="Clientes y avisos" size="list" onClose={onClose}>
      <Tabs
        tabs={[
          { id: "warnings", label: `Avisos${problems?.length ? ` · ${problems.length}` : ""}` },
          { id: "clients", label: "Clientes" },
          { id: "inventory", label: "Inventario" },
        ]}
        current={tab}
        onChange={setTab}
      />
      <div style={{ marginTop: 16 }}>
        {tab === "warnings" && (
          <>
            {problems === null ? <Busy label="Buscando problemas…" /> : <ProblemList problems={problems} run={onResolve} askBlocked={askBlocked} />}
            {infos.length > 0 && (
              <div className="lz-block">
                <h3>Información</h3>
                <Findings findings={infos} />
              </div>
            )}
          </>
        )}
        {tab === "clients" && (
          <>
            {error && <Alert tone="danger">{error}</Alert>}
            <Summary status={status} refreshing={refreshing} onRefresh={onRefresh} onNavigate={() => onClose()} />
            <div className="lz-block">
              <h3>Probar en los clientes</h3>
              <p className="lz-hint" style={{ marginTop: 0 }}>
                Reins abre cada cliente con su configuración real, en solo lectura, y le pregunta qué tiene cargado. Tarda entre 15 s y 4 minutos.
              </p>
              <div className="lz-actions">
                {status.detections
                  .filter((d) => d.binary)
                  .map((d) => (
                    <button key={d.provider} type="button" className="lz-btn line" disabled={probing !== null} onClick={() => probe(d.provider)}>
                      {probing === d.provider ? "Probando…" : `Probar con ${providerName[d.provider]}`}
                    </button>
                  ))}
              </div>
              {(Object.entries(verify) as [Provider, VerifyReport][]).map(([p, r]) => {
                const missing = r.items.filter((i) => i.outcome === "missing");
                const verified = r.items.filter((i) => i.outcome === "verified").length;
                const foreign = r.items.filter((i) => i.outcome === "foreign").length;
                return (
                  <div key={p}>
                    <div className={missing.length ? "lz-probe warn" : "lz-probe ok"}>
                      <Icon name={missing.length ? "ring" : "check"} />
                      <span>
                        {providerName[p]}: {count(verified, "pieza verificada", "piezas verificadas")}
                        {missing.length ? `, ${count(missing.length, "no cargada", "no cargadas")}` : ""}
                        {foreign ? `, ${count(foreign, "fuera de Reins", "fuera de Reins")}` : ""} · {Math.round(r.seconds)} s
                      </span>
                    </div>
                    {missing.length > 0 && (
                      <ul className="lz-plain">
                        {missing.map((m) => (
                          <li key={`${m.kind}:${m.name}`}>
                            <b>{m.name}</b>
                            {m.detail ? ` · ${m.detail}` : ""}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                );
              })}
            </div>
            <div className="lz-block">
              <h3>Abrir en la terminal</h3>
              <form
                className="lz-form"
                style={{ display: "flex", gap: 8, flexWrap: "wrap" }}
                onSubmit={(e) => e.preventDefault()}
              >
                <label htmlFor="lz-term-dir" className="lz-sr">
                  Carpeta
                </label>
                <input id="lz-term-dir" placeholder="Carpeta del proyecto (opcional)" value={dir} onChange={(e) => setDir(e.target.value)} style={{ flex: 1, minWidth: 220 }} />
                {status.detections
                  .filter((d) => d.binary)
                  .map((d) => (
                    <button key={d.provider} type="button" className="lz-btn line" onClick={() => api.openTerminal(d.provider, dir || status.paths.home).catch((err) => setError(errorText(err)))}>
                      Abrir {providerName[d.provider]}
                    </button>
                  ))}
              </form>
            </div>
          </>
        )}
        {tab === "inventory" && <Inventory inventories={status.inventories} />}
      </div>
    </Sheet>
  );
}

/** Historial: revertir la última aplicación y versiones de la política. */
export function HistorySheet({ onChanged, onClose }: { onChanged: () => void; onClose: () => void }) {
  const [tab, setTab] = useState<"applied" | "policy">("applied");
  const [confirm, setConfirm] = useState(false);
  const [result, setResult] = useState<{ tone: "success" | "danger"; text: string } | null>(null);
  const [revision, setRevision] = useState(0);

  async function rollback() {
    setConfirm(false);
    try {
      const report = await api.rollback();
      setResult({ tone: "success", text: `Revertido el respaldo ${report.backup} (${count(report.restored.length, "archivo", "archivos")}).` });
      onChanged();
    } catch (err) {
      setResult({ tone: "danger", text: errorText(err) });
    }
  }

  return (
    <Sheet title="Historial" size="list" onClose={onClose}>
      <Tabs
        tabs={[
          { id: "applied", label: "Aplicaciones" },
          { id: "policy", label: "Versiones de la política" },
        ]}
        current={tab}
        onChange={setTab}
      />
      <div style={{ marginTop: 16 }}>
        {tab === "applied" && (
          <>
            <p className="lz-lead">Antes de cada aplicación, Reins guarda un respaldo de los archivos que va a tocar. Puedes volver al estado anterior.</p>
            {result && <Alert tone={result.tone}>{result.text}</Alert>}
            <div className="lz-actions">
              {confirm ? (
                <>
                  <button type="button" className="lz-btn primary" autoFocus onClick={rollback}>
                    Revertir ahora
                  </button>
                  <button type="button" className="lz-btn line" onClick={() => setConfirm(false)}>
                    Cancelar
                  </button>
                  <span className="lz-hint" style={{ margin: 0 }}>Si algún archivo cambió después, no se toca nada.</span>
                </>
              ) : (
                <button type="button" className="lz-btn line" onClick={() => setConfirm(true)}>
                  Revertir la última aplicación
                </button>
              )}
            </div>
          </>
        )}
        {tab === "policy" && (
          <PolicyHistory
            revision={revision}
            onChanged={() => {
              setRevision((r) => r + 1);
              onChanged();
            }}
          />
        )}
      </div>
    </Sheet>
  );
}
