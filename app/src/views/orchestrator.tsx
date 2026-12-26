// Ajustes del agente principal (modelo y esfuerzo por cliente, y delegación), compartidos por
// la pestaña «Ajustes» de su vista de pieza (docs/spec/20-vista-pieza.md). Trabajan sobre un
// borrador de la capa y solo tocan `[orchestrator]` y `[delegation]`; guardar es cosa de quien
// los aloja, siempre a través del núcleo.

import { useState } from "react";
import { api, errorText, providerName } from "../api";
import { Alert, Badge, Busy, Section } from "../components";
import { type ChainStep, EffortPicker, ModelPicker, resolveChain, Segmented } from "../pickers";
import type { DelegationReport, DelegationTarget, Layer, ModelChoice, NativeDefaults, Provider } from "../types";
import { tr } from "../i18n";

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
    before: ctx.isPolicy ? [] : [{ label: tr("Política corporativa", "Corporate policy"), value: policyValue }],
    after: [{ label: tr(`Configuración actual de ${providerName[provider]} (${native?.source ?? "sin leer"})`, `Current configuration of ${providerName[provider]} (${native?.source ?? "not read"})`), value: native?.value ?? null }],
  };
}

/** Valor real del agente principal con el borrador actual. */
export function principalValue(ctx: EditorContext, draft: Layer, provider: Provider, field: ChoiceField): string | null {
  const { before, after } = principalSteps(ctx, provider, field);
  return resolveChain([...before, { label: tr("perfil", "profile"), value: draft.orchestrator?.[provider]?.[field] ?? null }, ...after]).value;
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
    <Section title={tr("Agente principal", "Main agent")}>
        <p className="lead">
          {tr("El modelo con el que hablas en cada cliente. Los subagentes lo heredan salvo que elijas otro. «No cambiar» deja el que ya tiene el cliente, y aquí ves cuál es.", "The model you talk to in each client. Subagents inherit it unless you choose another. “Do not change” leaves the one the client already has, and here you see which one it is.")}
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
                label={tr(`Modelo en ${providerName[provider]}`, `Model in ${providerName[provider]}`)}
                provider={provider}
                value={own}
                onChange={(value) => setChoice(provider, { model: value })}
                inheritTitle={tr("No cambiar", "Do not change")}
                inherited={inheritedModel.value}
                inheritedSource={inheritedModel.index >= 0 ? [...model.before, ...model.after][inheritedModel.index].label : tr("predeterminado del cliente", "client default")}
                team={ctx.models[provider] ?? []}
                hint={
                  policyModel && own && own !== policyModel
                    ? tr(`La política corporativa fija ${policyModel}: este valor no se aplica.`, `The corporate policy sets ${policyModel}: this value is not applied.`)
                    : heirs.length > 0
                      ? tr(`Lo heredan: ${heirs.map((a) => a.name).join(", ")}.`, `Inherited by: ${heirs.map((a) => a.name).join(", ")}.`)
                      : undefined
                }
              />
              <EffortPicker
                label={tr(`Esfuerzo en ${providerName[provider]}`, `Effort in ${providerName[provider]}`)}
                value={draft.orchestrator?.[provider]?.effort ?? null}
                onChange={(value) => setChoice(provider, { effort: value as ModelChoice["effort"] })}
                before={effort.before}
                after={effort.after}
                inheritTitle={tr("No cambiar", "Do not change")}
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
    <Section title={tr("¿Quién hace el trabajo?", "Who does the work?")}>
      <p className="lead">{tr("Así reparte las tareas el agente principal con esta configuración.", "This is how the main agent splits up tasks with this configuration.")}</p>
      <div className="flow" aria-label={tr("Reparto del trabajo", "How the work is split")}>
        <div className="flow-node">
          <span className="kind">{tr("Agente principal", "Main agent")}</span>
          <strong>Claude Code · {claudeModel ?? tr("predeterminado", "default")}</strong>
          <span>{tr("Recibe tus mensajes", "Receives your messages")}</span>
        </div>
        <div className={enabled === false ? "flow-node off" : "flow-node"}>
          <span className="kind">{tr("Subagentes (", "Subagents (")}{agents.length})</span>
          <strong>{enabled === false ? tr("Desactivado", "Off") : agents.length ? agents.map((a) => a.name).join(", ") : tr("Ninguno propio", "None of its own")}</strong>
          <span>{enabled === false ? tr("El agente principal hace todo él mismo", "The main agent does everything itself") : tr("Les pasa tareas concretas", "It hands them specific tasks")}</span>
        </div>
        <div className={toCodex ? "flow-node" : "flow-node off"}>
          <span className="kind">{tr("Codex como ayudante", "Codex as a helper")}</span>
          <strong>{toCodex ? tr("Activado", "On") : tr("Desactivado", "Off")}</strong>
          <span>{toCodex ? tr("Claude Code puede pasarle tareas", "Claude Code can hand it tasks") : tr("Claude Code no le pasa tareas", "Claude Code does not hand it tasks")}</span>
        </div>
      </div>
      {policy?.delegation?.enabled != null && (
        <Alert tone="info">{tr("La política corporativa decide si se delega en subagentes; tu perfil no puede cambiarlo.", "The corporate policy decides whether work is delegated to subagents; your profile cannot change it.")}</Alert>
      )}
      <Segmented<Tri>
        label={tr("Puede delegar en subagentes", "Can delegate to subagents")}
        value={toTri(draft.delegation?.enabled)}
        options={[
          { value: "yes", label: tr("Sí", "Yes") },
          { value: "no", label: "No" },
          { value: "keep", label: tr("No cambiar", "Do not change") },
        ]}
        onChange={(v) => update((l) => ({ ...l, delegation: { ...l.delegation, enabled: fromTri(v) } }))}
      />
      <p className="hint">
        {tr("«No» quita a Claude Code la herramienta de subagentes (incluidos los integrados) y desactiva los agentes en Codex. «No cambiar» deja lo que tenga cada cliente.", "“No” removes the subagent tool from Claude Code (including the built-in ones) and turns off agents in Codex. “Do not change” leaves what each client has.")}
      </p>
      <Segmented<Tri>
        label={tr("Claude Code puede pasar tareas a Codex", "Claude Code can hand tasks to Codex")}
        value={toTri(draft.delegation?.claude_to_codex)}
        options={[
          { value: "yes", label: tr("Sí", "Yes") },
          { value: "no", label: "No" },
          { value: "keep", label: tr("No cambiar", "Do not change") },
        ]}
        onChange={(v) => update((l) => ({ ...l, delegation: { ...l.delegation, claude_to_codex: fromTri(v) } }))}
      />
      <p className="hint">
        {plugin ? (
          <>
            <Badge tone="success">{tr("plugin detectado", "plugin detected")}</Badge> <code>{plugin}</code>{tr(": Reins lo activa o desactiva según esta opción.", ": Reins turns it on or off according to this option.")}
          </>
        ) : (
          <>
            <Badge tone="warning">{tr("plugin no instalado", "plugin not installed")}</Badge>{tr(" Necesita el plugin oficial de Codex para Claude Code. Instálalo en Claude Code con", " It needs the official Codex plugin for Claude Code. Install it in Claude Code with")}{" "}
            <code>/plugin marketplace add openai/codex-plugin-cc</code>.
          </>
        )}
      </p>

      <div className="probe">
        <strong>{tr("Comprobarlo con una sesión real", "Check it with a real session")}</strong>
        <p className="hint">
          {tr("Reins abre Claude Code en solo lectura, en una carpeta temporal, y mira en qué subagente delega. Prueba lo que hay aplicado ahora (aplica antes los cambios de «Cambios»). Usa tu cuenta: cada prueba cuesta unos 0,20 USD y tarda unos segundos.", "Reins opens Claude Code read-only, in a temporary folder, and looks at which subagent it delegates to. It tests what is applied now (apply the changes in “Changes” first). It uses your account: each test costs about 0.20 USD and takes a few seconds.")}
        </p>
        {!claudeReady && <Alert tone="warning">{tr("Claude Code no está instalado o no está en el PATH.", "Claude Code is not installed or is not in the PATH.")}</Alert>}
        <div className="row-actions">
          {agents.length > 0 && (
            <>
              <select aria-label={tr("Subagente a probar", "Subagent to test")} value={target} onChange={(e) => setTarget(e.target.value)} style={{ width: "auto" }}>
                {agents.map((a) => (
                  <option key={a.name} value={a.name}>
                    {a.name}
                  </option>
                ))}
              </select>
              <button type="button" disabled={!claudeReady || running !== null || !target} onClick={() => probe({ kind: "agent", name: target })}>
                {tr("¿Delega en este subagente?", "Does it delegate to this subagent?")}
              </button>
            </>
          )}
          <button type="button" disabled={!claudeReady || running !== null} onClick={() => probe({ kind: "disabled" })}>
            {tr("¿Está desactivada?", "Is it turned off?")}
          </button>
          <button type="button" disabled={!claudeReady || running !== null} onClick={() => probe({ kind: "codex" })}>
            {tr("¿Pasa tareas a Codex?", "Does it hand tasks to Codex?")}
          </button>
          {running && (
            <button type="button" className="quiet" onClick={() => api.cancelAgent()}>
              {tr("Cancelar", "Cancel")}
            </button>
          )}
        </div>
        {running && <Busy label={tr("Claude Code está haciendo la prueba…", "Claude Code is running the test…")} />}
        {error && <Alert tone="danger">{error}</Alert>}
        {report && (
          <Alert tone={report.ok ? "success" : "warning"}>
            {report.summary}
            <br />
            <span className="meta">
              {report.delegated_to.length > 0 ? tr(`Delegó en: ${report.delegated_to.join(", ")}. `, `Delegated to: ${report.delegated_to.join(", ")}. `) : ""}
              {report.seconds} s{report.cost_usd != null ? ` · ${report.cost_usd.toFixed(2)} USD` : ""}
            </span>
          </Alert>
        )}
      </div>
    </Section>
  );
}

