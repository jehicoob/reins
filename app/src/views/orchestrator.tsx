// Ajustes del agente principal (modelo y esfuerzo por cliente, y delegación), compartidos por
// la pestaña «Ajustes» de su vista de pieza (docs/spec/20-vista-pieza.md). Trabajan sobre un
// borrador de la capa y solo tocan `[orchestrator]` y `[delegation]`; guardar es cosa de quien
// los aloja, siempre a través del núcleo.

import { useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Badge, Busy, Section } from "../components";
import { type ChainStep, EffortPicker, ModelPicker, resolveChain, Segmented } from "../pickers";
import type { DelegationReport, DelegationTarget, Layer, ModelChoice, NativeDefaults, Provider } from "../types";

const PROVIDERS: Provider[] = ["claude", "codex"];

/** Lo que el editor necesita para mostrar valores heredados reales. */
export interface EditorContext {
  isPolicy: boolean;
  policy: Layer | null;
  defaults: NativeDefaults | null;
  models: Partial<Record<Provider, string[]>>;
  agents: Provider[];
}

export type ChoiceField = "model" | "effort";

/** Cadena del agente principal: la política gana sobre el perfil; después, el cliente. */
export function principalSteps(ctx: EditorContext, provider: Provider, field: ChoiceField): { before: ChainStep[]; after: ChainStep[] } {
  const native = ctx.defaults?.[provider][field];
  const policyValue = ctx.isPolicy ? null : (ctx.policy?.orchestrator?.[provider]?.[field] ?? null);
  return {
    before: ctx.isPolicy ? [] : [{ label: "Política corporativa", value: policyValue }],
    after: [{ label: `Configuración actual de ${providerName[provider]} (${native?.source ?? "sin leer"})`, value: native?.value ?? null }],
  };
}

/** Valor real del agente principal con el borrador actual. */
export function principalValue(ctx: EditorContext, draft: Layer, provider: Provider, field: ChoiceField): string | null {
  const { before, after } = principalSteps(ctx, provider, field);
  return resolveChain([...before, { label: "perfil", value: draft.orchestrator?.[provider]?.[field] ?? null }, ...after]).value;
}

/** Modelo y esfuerzo del agente principal en cada cliente. */
export function OrchestratorSection({ draft, update, ctx }: { draft: Layer; update: (f: (l: Layer) => Layer) => void; ctx: EditorContext }) {
  const setChoice = (provider: Provider, change: Partial<ModelChoice>) =>
    update((l) => {
      const current = l.orchestrator?.[provider] ?? { model: null, effort: null };
      const next = { ...current, ...change };
      const map = { ...(l.orchestrator ?? {}) };
      if (!next.model && !next.effort) delete map[provider];
      else map[provider] = next;
      return { ...l, orchestrator: map };
    });
  const agents = draft.agents ?? [];

  return (
    <Section title="Agente principal">
        <p className="lead">
          El modelo con el que hablas en cada cliente. Los subagentes lo heredan salvo que elijas otro. «No cambiar» deja el que ya tiene
          el cliente, y aquí ves cuál es.
        </p>
        {PROVIDERS.map((provider) => {
          const model = principalSteps(ctx, provider, "model");
          const effort = principalSteps(ctx, provider, "effort");
          const inheritedModel = resolveChain([...model.before, ...model.after]);
          const policyModel = model.before[0]?.value ?? null;
          const own = draft.orchestrator?.[provider]?.model ?? null;
          const heirs = agents.filter(
            (a) => (!a.providers?.length || a.providers.includes(provider)) && !a.models?.[provider]?.model && !Object.keys(a.files ?? {}).length,
          );
          return (
            <div key={provider} className="stack-fields">
              <ModelPicker
                label={`Modelo en ${providerName[provider]}`}
                provider={provider}
                value={own}
                onChange={(value) => setChoice(provider, { model: value })}
                inheritTitle="No cambiar"
                inherited={inheritedModel.value}
                inheritedSource={inheritedModel.index >= 0 ? [...model.before, ...model.after][inheritedModel.index].label : "predeterminado del cliente"}
                team={ctx.models[provider] ?? []}
                hint={
                  policyModel && own && own !== policyModel
                    ? `La política corporativa fija ${policyModel}: este valor no se aplica.`
                    : heirs.length > 0
                      ? `Lo heredan: ${heirs.map((a) => a.name).join(", ")}.`
                      : undefined
                }
              />
              <EffortPicker
                label={`Esfuerzo en ${providerName[provider]}`}
                value={draft.orchestrator?.[provider]?.effort ?? null}
                onChange={(value) => setChoice(provider, { effort: value as ModelChoice["effort"] })}
                before={effort.before}
                after={effort.after}
                inheritTitle="No cambiar"
              />
            </div>
          );
        })}
      </Section>
  );
}

type Tri = "yes" | "no" | "keep";
const toTri = (v: boolean | null | undefined): Tri => (v == null ? "keep" : v ? "yes" : "no");
const fromTri = (v: Tri) => (v === "keep" ? null : v === "yes");

/** «¿Quién hace el trabajo?»: diagrama, controles en lenguaje llano y pruebas reales. */
export function DelegationSection({ draft, update, ctx }: { draft: Layer; update: (f: (l: Layer) => Layer) => void; ctx: EditorContext }) {
  const agents = draft.agents ?? [];
  const policy = ctx.isPolicy ? null : ctx.policy;
  const enabled = policy?.delegation?.enabled ?? draft.delegation?.enabled;
  const toCodex = policy?.delegation?.claude_to_codex ?? draft.delegation?.claude_to_codex;
  const claudeModel = principalValue(ctx, draft, "claude", "model");
  const plugin = ctx.defaults?.codex_plugin ?? null;
  const [target, setTarget] = useState<string>(agents[0]?.name ?? "");
  const [running, setRunning] = useState<string | null>(null);
  const [report, setReport] = useState<DelegationReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const claudeReady = ctx.agents.includes("claude");

  async function probe(kind: DelegationTarget) {
    setRunning(kind.kind);
    setError(null);
    setReport(null);
    try {
      setReport(await api.verifyDelegation("claude", kind));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRunning(null);
    }
  }

  return (
    <Section title="¿Quién hace el trabajo?">
      <p className="lead">Así reparte las tareas el agente principal con esta configuración.</p>
      <div className="flow" aria-label="Reparto del trabajo">
        <div className="flow-node">
          <span className="kind">Agente principal</span>
          <strong>Claude Code · {claudeModel ?? "predeterminado"}</strong>
          <span>Recibe tus mensajes</span>
        </div>
        <div className={enabled === false ? "flow-node off" : "flow-node"}>
          <span className="kind">Subagentes ({agents.length})</span>
          <strong>{enabled === false ? "Desactivado" : agents.length ? agents.map((a) => a.name).join(", ") : "Ninguno propio"}</strong>
          <span>{enabled === false ? "El agente principal hace todo él mismo" : "Les pasa tareas concretas"}</span>
        </div>
        <div className={toCodex ? "flow-node" : "flow-node off"}>
          <span className="kind">Codex como ayudante</span>
          <strong>{toCodex ? "Activado" : "Desactivado"}</strong>
          <span>{toCodex ? "Claude Code puede pasarle tareas" : "Claude Code no le pasa tareas"}</span>
        </div>
      </div>
      {policy?.delegation?.enabled != null && (
        <Alert tone="info">La política corporativa decide si se delega en subagentes; tu perfil no puede cambiarlo.</Alert>
      )}
      <Segmented<Tri>
        label="Puede delegar en subagentes"
        value={toTri(draft.delegation?.enabled)}
        options={[
          { value: "yes", label: "Sí" },
          { value: "no", label: "No" },
          { value: "keep", label: "No cambiar" },
        ]}
        onChange={(v) => update((l) => ({ ...l, delegation: { ...l.delegation, enabled: fromTri(v) } }))}
      />
      <p className="hint">
        «No» quita a Claude Code la herramienta de subagentes (incluidos los integrados) y desactiva los agentes en Codex. «No cambiar» deja lo
        que tenga cada cliente.
      </p>
      <Segmented<Tri>
        label="Claude Code puede pasar tareas a Codex"
        value={toTri(draft.delegation?.claude_to_codex)}
        options={[
          { value: "yes", label: "Sí" },
          { value: "no", label: "No" },
          { value: "keep", label: "No cambiar" },
        ]}
        onChange={(v) => update((l) => ({ ...l, delegation: { ...l.delegation, claude_to_codex: fromTri(v) } }))}
      />
      <p className="hint">
        {plugin ? (
          <>
            <Badge tone="success">plugin detectado</Badge> <code>{plugin}</code>: Reins lo activa o desactiva según esta opción.
          </>
        ) : (
          <>
            <Badge tone="warning">plugin no instalado</Badge> Necesita el plugin oficial de Codex para Claude Code. Instálalo en Claude Code con{" "}
            <code>/plugin marketplace add openai/codex-plugin-cc</code>.
          </>
        )}
      </p>

      <div className="probe">
        <strong>Comprobarlo con una sesión real</strong>
        <p className="hint">
          Reins abre Claude Code en solo lectura, en una carpeta temporal, y mira en qué subagente delega. Prueba lo que hay aplicado ahora
          (aplica antes los cambios de «Cambios»). Usa tu cuenta: cada prueba cuesta unos 0,20 USD y tarda unos segundos.
        </p>
        {!claudeReady && <Alert tone="warning">Claude Code no está instalado o no está en el PATH.</Alert>}
        <div className="row-actions">
          {agents.length > 0 && (
            <>
              <select aria-label="Subagente a probar" value={target} onChange={(e) => setTarget(e.target.value)} style={{ width: "auto" }}>
                {agents.map((a) => (
                  <option key={a.name} value={a.name}>
                    {a.name}
                  </option>
                ))}
              </select>
              <button type="button" disabled={!claudeReady || running !== null || !target} onClick={() => probe({ kind: "agent", name: target })}>
                ¿Delega en este subagente?
              </button>
            </>
          )}
          <button type="button" disabled={!claudeReady || running !== null} onClick={() => probe({ kind: "disabled" })}>
            ¿Está desactivada?
          </button>
          <button type="button" disabled={!claudeReady || running !== null} onClick={() => probe({ kind: "codex" })}>
            ¿Pasa tareas a Codex?
          </button>
          {running && (
            <button type="button" className="quiet" onClick={() => api.cancelAgent()}>
              Cancelar
            </button>
          )}
        </div>
        {running && <Busy label="Claude Code está haciendo la prueba…" />}
        {error && <Alert tone="danger">{error}</Alert>}
        {report && (
          <Alert tone={report.ok ? "success" : "warning"}>
            {report.summary}
            <br />
            <span className="meta">
              {report.delegated_to.length > 0 ? `Delegó en: ${report.delegated_to.join(", ")}. ` : ""}
              {report.seconds} s{report.cost_usd != null ? ` · ${report.cost_usd.toFixed(2)} USD` : ""}
            </span>
          </Alert>
        )}
      </div>
    </Section>
  );
}

