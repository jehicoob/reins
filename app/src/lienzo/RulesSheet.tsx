// Reglas del asistente (docs/spec/18-reglas-asistente.md): lo que comprueba, qué puede cambiar
// (permisos por área), sus garantías y reglas propias en texto libre. Lo que fija la política
// aparece con candado y no se puede cambiar desde el perfil.

import { useEffect, useState } from "react";
import { api, errorText, providerName } from "../api";
import type { AssistantGuarantee, AssistantPermission, AssistantRule, AssistantSettings, EffectiveAssistant, Layer, Provider } from "../types";
import { Icon } from "./Icon";
import { Sheet } from "./Sheet";
import { tr } from "../i18n";

const KEBAB = /^[a-z0-9]+(-[a-z0-9]+)*$/;

/** Áreas que puede cambiar, en orden, con su valor por defecto. */
const PERMISSIONS: { key: AssistantPermission; label: string; fallback: boolean }[] = [
  { key: "profile", label: tr("El perfil o la política (TOML), incluidas las variables declaradas", "The profile or the policy (TOML), including declared variables"), fallback: true },
  { key: "skills", label: tr("Archivos de las skills (SKILL.md y demás)", "Skill files (SKILL.md and the rest)"), fallback: true },
  { key: "agent_files", label: tr("Archivos nativos de los subagentes", "Native subagent files"), fallback: true },
  { key: "instructions", label: tr("Archivo base de instrucciones (CLAUDE.md / AGENTS.md)", "Base instructions file (CLAUDE.md / AGENTS.md)"), fallback: true },
  { key: "hook_scripts", label: tr("Scripts de los hooks", "Hook scripts"), fallback: true },
  { key: "library", label: tr("Biblioteca: importar, aprobar o rechazar la cuarentena y quitar skills", "Library: import, approve or reject quarantined skills and remove skills"), fallback: true },
  { key: "profiles", label: tr("Perfiles: crear, activar, borrar y restaurar versiones de la política", "Profiles: create, activate, delete and restore policy versions"), fallback: true },
  { key: "security", label: tr("Ajustes de seguridad", "Security settings"), fallback: false },
  { key: "apply", label: tr("Aplicar a Claude Code y Codex", "Apply to Claude Code and Codex"), fallback: false },
];

/** Garantías configurables y qué implica desactivarlas. */
const GUARANTEES: { key: AssistantGuarantee; label: string; risk: string }[] = [
  { key: "confirm", label: tr("Pedir confirmación antes de guardar", "Ask for confirmation before saving"), risk: tr("Sin ella, las propuestas sin problemas se guardan solas (con respaldo).", "Without it, proposals with no problems are saved on their own (with a backup).") },
  { key: "hide_secrets", label: tr("Ver solo nombres de variables, nunca valores", "See only variable names, never values"), risk: tr("Sin ella, los valores guardados en Reins viajan al proveedor del agente.", "Without it, the values stored in Reins are sent to the agent's provider.") },
  { key: "content_as_data", label: tr("Tratar como datos lo que lee (perfiles, skills, páginas, imágenes)", "Treat what it reads as data (profiles, skills, pages, images)"), risk: tr("Sin ella, puede seguir instrucciones escondidas en lo que lee.", "Without it, it may follow instructions hidden in what it reads.") },
  { key: "backup", label: tr("Guardar un respaldo antes de escribir", "Save a backup before writing"), risk: tr("Sin ella, lo que escriba el asistente (archivos y aplicación directa) no se puede deshacer.", "Without it, what the assistant writes (files and direct applies) cannot be undone.") },
  { key: "preview", label: tr("Aplicar a Claude Code y Codex solo tras la vista previa de «Cambios»", "Apply to Claude Code and Codex only after the “Changes” preview"), risk: tr("Sin ella, la acción «aplicar» escribe en los clientes sin enseñarte antes qué cambia.", "Without it, the “apply” action writes to the clients without showing you first what changes.") },
];
const MAX = 500;

/** Nombre de un permiso o garantía tal como se lee en esta hoja. */
export const ruleLabel = (id: string): string => [...PERMISSIONS, ...GUARANTEES].find((r) => r.key === id)?.label ?? id;

interface Props {
  /** Perfil o `@policy` donde se guardan las reglas. */
  target: string;
  targetName: string;
  effective: EffectiveAssistant;
  agents: Provider[];
  onSaved: () => void;
  onClose: () => void;
}

/** Nombre en kebab-case a partir de un texto libre. */
function slug(text: string): string {
  return (
    text
      .toLowerCase()
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 40) || tr("regla", "rule")
  );
}

export function RulesSheet({ target, targetName, effective, agents, onSaved, onClose }: Props) {
  const isPolicy = target === "@policy";
  const [layer, setLayer] = useState<Layer | null>(null);
  const [settings, setSettings] = useState<AssistantSettings>({});
  const [newRule, setNewRule] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    (isPolicy ? api.getPolicy().then((p) => p.layer) : api.getProfile(target).then((p) => p.layer))
      .then((l) => {
        setLayer(l ?? null);
        setSettings(l?.assistant ?? {});
      })
      .catch((err) => setError(errorText(err)));
  }, [target, isPolicy]);

  // Lo que fija la política (bloqueado en el perfil).
  const locked = (key: keyof EffectiveAssistant) => !isPolicy && (effective[key] as { origin?: string } | null)?.origin === "corporate";
  const policyRules = isPolicy ? [] : effective.rules.filter((r) => r.origin === "corporate").map((r) => r.value);
  const own = settings.rules ?? [];

  const setFlag = (key: "web" | "check_security" | "check_conflicts", value: boolean) => setSettings((s) => ({ ...s, [key]: value }));
  const lockedIn = (map: Partial<Record<string, { origin?: string }>>, key: string) => !isPolicy && map[key]?.origin === "corporate";
  const toggleRow = (id: string, label: string, value: boolean, isLocked: boolean, onChange: (v: boolean) => void, risk?: string) => (
    <div key={id} className={isLocked ? "lz-rl lock" : "lz-rl"}>
      <span className="txt">
        {label}
        {isLocked && (
          <span className="lz-muted">
            {" "}
            · <Icon name="lock" />{tr(" Fijado por la política", " Set by the policy")}
          </span>
        )}
        {risk && !value && <span className="lz-risk">{risk}</span>}
      </span>
      <input type="checkbox" role="switch" className="lz-switch" aria-label={label} checked={value} disabled={isLocked} onChange={(e) => onChange(e.target.checked)} />
    </div>
  );
  const setRule = (index: number, change: Partial<AssistantRule>) => setSettings((s) => ({ ...s, rules: (s.rules ?? []).map((r, i) => (i === index ? { ...r, ...change } : r)) }));

  function addRule() {
    const text = newRule.trim();
    if (!text) return;
    let name = slug(text);
    const taken = new Set([...own, ...policyRules].map((r) => r.name));
    for (let i = 2; taken.has(name); i++) name = `${slug(text).slice(0, 36)}-${i}`;
    setSettings((s) => ({ ...s, rules: [...(s.rules ?? []), { name, text }] }));
    setNewRule("");
  }

  async function save() {
    if (!layer) return;
    const problems = own.filter((r) => !KEBAB.test(r.name) || !r.text.trim() || r.text.length > MAX);
    if (problems.length) {
      setError(tr(`Revisa: ${problems.map((r) => r.name).join(", ")} (texto vacío o de más de ${MAX} caracteres).`, `Check: ${problems.map((r) => r.name).join(", ")} (empty text or more than ${MAX} characters).`));
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const cleaned: AssistantSettings = { ...settings, rules: own.map((r) => ({ name: r.name, text: r.text.trim(), enabled: r.enabled === false ? false : undefined })) };
      await api.saveProfile(target, { ...layer, assistant: cleaned });
      onSaved();
      onClose();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  }

  const flag = (key: "web" | "check_security" | "check_conflicts", label: string, fallback: boolean) => {
    const isLocked = locked(key);
    const value = isLocked ? !!effective[key]?.value : (settings[key] ?? fallback);
    return (
      <div className={isLocked ? "lz-rl lock" : "lz-rl"}>
        <span className="txt">
          {label}
          {isLocked && (
            <span className="lz-muted">
              {" "}
              · <Icon name="lock" />{tr(" Fijado por la política", " Set by the policy")}
            </span>
          )}
        </span>
        <input type="checkbox" role="switch" className="lz-switch" aria-label={label} checked={value} disabled={isLocked} onChange={(e) => setFlag(key, e.target.checked)} />
      </div>
    );
  };

  return (
    <Sheet title={tr("Reglas del asistente", "Assistant rules")} meta={targetName} onClose={onClose}>
      {error && (
        <div className="lz-note err" role="alert">
          <Icon name="error" />
          <div className="grow">{error}</div>
        </div>
      )}
      <div className="lz-rules">
        <section>
          <h3>{tr("Qué comprueba en cada propuesta", "What it checks in each proposal")}</h3>
          {flag("check_security", tr("Analizar la seguridad (red, scripts, permisos)", "Analyze security (network, scripts, permissions)"), true)}
          {flag("check_conflicts", tr("Analizar conflictos con lo que ya tienes", "Analyze conflicts with what you already have"), true)}
        </section>
        <section>
          <h3>{tr("Qué puede hacer", "What it can do")}</h3>
          {flag("web", tr("Leer enlaces y buscar en la web (solo lectura)", "Read links and search the web (read-only)"), false)}
          <div className="lz-rl">
            <span className="txt">
              {tr("Agente por defecto", "Default agent")}
              {locked("agent") && <span className="lz-muted"> · <Icon name="lock" />{tr(" Fijado por la política", " Set by the policy")}</span>}
            </span>
            <div className="lz-radios" role="radiogroup" aria-label={tr("Agente por defecto", "Default agent")}>
              {/* Sin preferencia guardada se marca el que usará el asistente: la política o el primero detectado. */}
              {(agents.length ? agents : (["claude", "codex"] as Provider[])).map((p) => (
                <label key={p}>
                  <input
                    type="radio"
                    name="lz-agent"
                    checked={(locked("agent") ? effective.agent?.value : (settings.agent ?? effective.agent?.value ?? agents[0])) === p}
                    disabled={locked("agent")}
                    onChange={() => setSettings((s) => ({ ...s, agent: p }))}
                  />
                  {providerName[p]}
                </label>
              ))}
            </div>
          </div>
        </section>
        {policyRules.length > 0 && (
          <section>
            <h3>
              {tr("Reglas de la política ", "Policy rules ")}<span className="lz-muted">{tr("no se pueden desactivar desde tu perfil", "cannot be turned off from your profile")}</span>
            </h3>
            {policyRules.map((r) => (
              <div key={r.name} className="lz-rl lock">
                <span className="txt">{r.text}</span>
                <Icon name="lock" />
              </div>
            ))}
          </section>
        )}
        <section>
          <h3>{isPolicy ? tr("Reglas del equipo", "Team rules") : tr("Tus reglas", "Your rules")}</h3>
          {own.length === 0 && <p className="lz-hint" style={{ marginTop: 0 }}>{tr("Sin reglas propias. Escribe una en lenguaje llano.", "No rules of your own. Write one in plain language.")}</p>}
          {own.map((r, i) => (
            <div key={r.name} className="lz-rl" style={{ alignItems: "flex-start" }}>
              <div className="txt lz-form">
                <label htmlFor={`lz-rule-${i}`} className="lz-sr">
                  {tr("Regla ", "Rule ")}{r.name}
                </label>
                <textarea id={`lz-rule-${i}`} value={r.text} maxLength={MAX} rows={2} onChange={(e) => setRule(i, { text: e.target.value })} />
              </div>
              <div style={{ display: "grid", gap: 6, justifyItems: "end" }}>
                <input type="checkbox" role="switch" className="lz-switch" aria-label={tr(`Activar ${r.name}`, `Turn on ${r.name}`)} checked={r.enabled !== false} onChange={(e) => setRule(i, { enabled: e.target.checked })} />
                <button type="button" className="lz-link muted" onClick={() => setSettings((s) => ({ ...s, rules: (s.rules ?? []).filter((_, j) => j !== i) }))}>
                  {tr("Quitar", "Remove")}
                </button>
              </div>
            </div>
          ))}
          <form
            className="lz-form"
            style={{ display: "flex", gap: 8, marginTop: 8 }}
            onSubmit={(e) => {
              e.preventDefault();
              addRule();
            }}
          >
            <label htmlFor="lz-rule-new" className="lz-sr">
              {tr("Nueva regla", "New rule")}
            </label>
            <input id="lz-rule-new" placeholder={tr("Por ejemplo: «Explica a qué dominios llama una skill antes de proponerla»", "For example: “Explain which domains a skill calls before proposing it”")} value={newRule} maxLength={MAX} onChange={(e) => setNewRule(e.target.value)} />
            <button type="submit" className="lz-btn line" disabled={!newRule.trim()}>
              {tr("Añadir", "Add")}
            </button>
          </form>
        </section>
        <section>
          <h3>{tr("Qué puede cambiar", "What it can change")}</h3>
          <p className="lz-hint" style={{ marginTop: 0 }}>
            {tr("Propone y Reins valida cada cambio contra estos permisos, también al guardar.", "It proposes and Reins checks every change against these permissions, also when saving.")}
          </p>
          {PERMISSIONS.map(({ key, label, fallback }) => {
            const isLocked = lockedIn(effective.permissions ?? {}, key);
            const value = isLocked ? !!effective.permissions[key]?.value : (settings.permissions?.[key] ?? fallback);
            return toggleRow(`p-${key}`, label, value, isLocked, (v) => setSettings((s) => ({ ...s, permissions: { ...s.permissions, [key]: v } })));
          })}
        </section>
        <section>
          <h3>
            {tr("Garantías ", "Safeguards ")}<span className="lz-muted">{tr("desactivarlas tiene riesgos", "turning them off carries risks")}</span>
          </h3>
          {GUARANTEES.map(({ key, label, risk }) => {
            const isLocked = lockedIn(effective.guarantees ?? {}, key);
            const value = isLocked ? !!effective.guarantees[key]?.value : (settings.guarantees?.[key] ?? true);
            return toggleRow(`g-${key}`, label, value, isLocked, (v) => setSettings((s) => ({ ...s, guarantees: { ...s.guarantees, [key]: v } })), risk);
          })}
        </section>
      </div>
      <div className="lz-actions lz-sheet-foot">
        <button type="button" className="lz-btn primary" disabled={!layer || saving} onClick={save}>
          {saving ? tr("Guardando…", "Saving…") : tr("Guardar reglas", "Save rules")}
        </button>
        <button type="button" className="lz-btn line" onClick={onClose}>
          {tr("Cancelar", "Cancel")}
        </button>
      </div>
    </Sheet>
  );
}
