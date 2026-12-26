// Perfiles personales y política corporativa: crear, activar, exportar e importar.

import { open, save } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { Menu } from "../pickers";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, Empty, Section, TextField, count } from "../components";
import type { BundleImport, BundleInfo, PolicyDetail, ProfileSummary } from "../types";
import { PolicyHistory } from "./PolicyHistory";
import { BundleSummary } from "./reports";
import { tr } from "../i18n";

type Feedback = { tone: "success" | "danger" | "warning"; text: string } | null;

const BUNDLE_FILTER = [{ name: tr("Paquete de Reins", "Reins package"), extensions: ["reins"] }];

export function Profiles({ onEdit, onChanged }: { onEdit: (id: string) => void; onChanged: () => void }) {
  const [profiles, setProfiles] = useState<ProfileSummary[] | null>(null);
  const [policy, setPolicy] = useState<PolicyDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [imported, setImported] = useState<BundleImport | null>(null);
  const [newName, setNewName] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [policyDraft, setPolicyDraft] = useState("");
  const [downgrade, setDowngrade] = useState<{ file: string; info: BundleInfo } | null>(null);

  const load = useCallback(() => {
    Promise.all([api.listProfiles(), api.getPolicy()])
      .then(([list, pol]) => {
        setProfiles(list);
        setPolicy(pol);
        setError(null);
      })
      .catch((err) => setError(errorText(err)));
  }, []);

  useEffect(load, [load]);

  /** Ejecuta una acción, muestra su resultado y recarga la lista. */
  async function run(label: string, action: () => Promise<string | void>) {
    setBusy(label);
    setFeedback(null);
    setImported(null);
    try {
      const text = await action();
      if (text) setFeedback({ tone: "success", text });
      load();
      onChanged();
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    } finally {
      setBusy(null);
    }
  }

  async function importBundle() {
    const file = await open({ multiple: false, directory: false, filters: BUNDLE_FILTER });
    if (typeof file !== "string") return;
    setBusy("import");
    setFeedback(null);
    setImported(null);
    setDowngrade(null);
    try {
      // Se inspecciona antes para avisar si la política entrante es más antigua que la activa.
      const info = await api.inspectBundle(file);
      if (info.downgrade) {
        setDowngrade({ file, info });
        return;
      }
      await finishImport(file, false);
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    } finally {
      setBusy(null);
    }
  }

  async function finishImport(file: string, allowDowngrade: boolean) {
    setImported(await api.importBundle(file, allowDowngrade));
    load();
    onChanged();
  }

  async function confirmDowngrade() {
    if (!downgrade) return;
    const { file } = downgrade;
    setDowngrade(null);
    setBusy("import");
    try {
      await finishImport(file, true);
    } catch (err) {
      setFeedback({ tone: "danger", text: errorText(err) });
    } finally {
      setBusy(null);
    }
  }

  async function exportTo(defaultName: string, action: (file: string) => Promise<{ file: string; warnings: string[] }>) {
    const file = await save({ defaultPath: `${defaultName}.reins`, filters: BUNDLE_FILTER });
    if (!file) return;
    await run("export", async () => {
      const report = await action(file);
      return [tr(`Paquete guardado en ${report.file}.`, `Package saved to ${report.file}.`), ...report.warnings].join(" ");
    });
  }

  if (error) return <Alert tone="danger">{tr("No se pudieron leer los perfiles: ", "Could not read the profiles: ")}{error}</Alert>;
  if (!profiles || !policy) return <Busy label={tr("Leyendo perfiles…", "Reading profiles…")} />;

  const locked = policy.layer?.security ? Object.entries(policy.layer.security).filter(([, v]) => v != null) : [];

  return (
    <>
      <Section
        title={tr("Perfiles", "Profiles")}
        actions={
          <button type="button" onClick={importBundle} disabled={busy !== null}>
            {busy === "import" ? tr("Importando…", "Importing…") : tr("Importar paquete .reins", "Import .reins package")}
          </button>
        }
      >
        <p className="lead">
          {tr("Un perfil reúne instrucciones, modelos, subagentes, MCP y skills. Solo uno está activo; activarlo no cambia nada hasta que apliques en «Cambios».", "A profile brings together instructions, models, subagents, MCP servers and skills. Only one is active; activating it changes nothing until you apply in “Changes”.")}
        </p>
        <form
          className="inline-form"
          onSubmit={(e) => {
            e.preventDefault();
            const name = newName.trim();
            if (!name) return;
            run("create", async () => {
              const id = await api.createProfile(name);
              setNewName("");
              return tr(`Perfil «${name}» creado (${id}).`, `Profile “${name}” created (${id}).`);
            });
          }}
        >
          <TextField label={tr("Nuevo perfil", "New profile")} value={newName} onChange={setNewName} placeholder={tr("Por ejemplo: Trabajo Acme", "For example: Work at Acme")} />
          <button type="submit" className="primary" disabled={!newName.trim() || busy !== null}>
            {tr("Crear", "Create")}
          </button>
        </form>

        {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
        {imported?.kind === "profile" && <BundleSummary result={imported} />}

        {profiles.length === 0 ? (
          <Empty>{tr("Todavía no hay perfiles. Crea uno o importa un paquete.", "There are no profiles yet. Create one or import a package.")}</Empty>
        ) : (
          <ul className="rows">
            {[...profiles].sort((a, b) => Number(b.active) - Number(a.active)).map((p) => (
              <li key={p.id} className="row">
                {p.active ? <Badge tone="success">{tr("activo", "active")}</Badge> : <Badge>{tr("inactivo", "inactive")}</Badge>}
                <div className="row-body">
                  <div className="row-title">
                    {p.name} <span className="muted">· {p.id}</span>
                  </div>
                  {p.description && <p>{p.description}</p>}
                  <p className="meta">
                    {count(p.agents, tr("subagente", "subagent"), tr("subagentes", "subagents"))} · {count(p.mcp, tr("servidor MCP", "MCP server"), tr("servidores MCP", "MCP servers"))} ·{" "}
                    {count(p.skills, "skill", "skills")}
                  </p>
                  {p.problem && <Alert tone="warning">{p.problem}</Alert>}
                  <div className="row-actions">
                    <button type="button" className="primary" onClick={() => onEdit(p.id)} disabled={p.problem !== null}>
                      {tr("Editar", "Edit")}
                    </button>
                    <Menu
                      items={[
                        ...(!p.active
                          ? [
                              {
                                label: tr("Activar", "Activate"),
                                disabled: busy !== null || p.problem !== null,
                                onClick: () =>
                                  run("activate", async () => {
                                    await api.activateProfile(p.id);
                                    return tr(`«${p.name}» es ahora el perfil activo. Revisa «Cambios» para aplicarlo.`, `“${p.name}” is now the active profile. Review “Changes” to apply it.`);
                                  }),
                              },
                            ]
                          : []),
                        {
                          label: tr("Duplicar", "Duplicate"),
                          disabled: busy !== null,
                          onClick: () =>
                            run("copy", async () => {
                              const id = await api.createProfile(tr(`${p.name} (copia)`, `${p.name} (copy)`), p.id);
                              return tr(`Copia creada (${id}).`, `Copy created (${id}).`);
                            }),
                        },
                        { label: tr("Exportar…", "Export…"), disabled: busy !== null, onClick: () => exportTo(p.id, (f) => api.exportProfile(p.id, f)) },
                        ...(!p.active ? [{ label: tr("Eliminar…", "Delete…"), danger: true, onClick: () => setConfirmDelete(p.id) }] : []),
                      ]}
                    />
                    {!p.active &&
                      confirmDelete === p.id && (
                        <>
                          <button type="button" onClick={() => setConfirmDelete(null)}>
                            {tr("Cancelar", "Cancel")}
                          </button>
                          <button
                            type="button"
                            className="danger"
                            autoFocus
                            onClick={() => {
                              setConfirmDelete(null);
                              run("delete", async () => {
                                await api.deleteProfile(p.id);
                                return tr(`Perfil «${p.name}» eliminado.`, `Profile “${p.name}” deleted.`);
                              });
                            }}
                          >
                            {tr("Confirmar eliminación", "Confirm deletion")}
                          </button>
                        </>
                      )}
                  </div>
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section
        title={tr("Política corporativa", "Corporate policy")}
        actions={
          <>
            <button type="button" onClick={importBundle} disabled={busy !== null}>
              {tr("Importar política", "Import policy")}
            </button>
            {policy.layer && (
              <button type="button" disabled={busy !== null} onClick={() => exportTo(tr("politica", "policy"), api.exportPolicy)}>
                {tr("Exportar", "Export")}
              </button>
            )}
          </>
        }
      >
        {downgrade && (
          <Alert tone="warning">
            <strong>
              {tr("El paquete trae la versión ", "The package brings version ")}{downgrade.info.version}{tr(" de «", " from “")}{downgrade.info.name ?? tr("la política", "the policy")}{tr("», anterior a la activa (", "”, earlier than the active one (")}{downgrade.info.current_version}).
            </strong>
            <p>{tr("Si continúas, reemplazará la política actual. La versión actual queda guardada en el historial.", "If you continue, it will replace the current policy. The current version is kept in the history.")}</p>
            <div className="row-actions">
              <button type="button" onClick={() => setDowngrade(null)}>
                {tr("Cancelar", "Cancel")}
              </button>
              <button type="button" className="danger" onClick={confirmDowngrade}>
                {tr("Importar de todos modos", "Import anyway")}
              </button>
            </div>
          </Alert>
        )}
        {imported?.kind === "policy" && <BundleSummary result={imported} />}
        {!policy.layer ? (
          <>
            <p>
              {tr("No hay política corporativa. Si tu empresa te entrega un paquete ", "There is no corporate policy. If your company gives you a ")}<code>.reins</code>{tr(" de tipo política, impórtalo aquí: siempre estará activa y prevalecerá sobre tu perfil. Si eres quien la administra, créala y edítala en «Editor».", " package of type policy, import it here: it will always be active and take precedence over your profile. If you are the one who manages it, create it and edit it in “Editor”.")}
            </p>
            <form
              className="inline-form"
              onSubmit={(e) => {
                e.preventDefault();
                const name = policyDraft.trim();
                if (!name) return;
                run("policy", async () => {
                  await api.createPolicy(name);
                  setPolicyDraft("");
                  return tr(`Política «${name}» creada. Edítala en «Editor».`, `Policy “${name}” created. Edit it in “Editor”.`);
                });
              }}
            >
              <TextField label={tr("Crear política", "Create policy")} value={policyDraft} onChange={setPolicyDraft} placeholder={tr("Por ejemplo: Acme", "For example: Acme")} />
              <button type="submit" disabled={!policyDraft.trim() || busy !== null}>
                {tr("Crear", "Create")}
              </button>
            </form>
          </>
        ) : (
          <>
            <p className="row-title">
              {policy.layer.meta?.name ?? tr("Política corporativa", "Corporate policy")}{" "}
              {policy.layer.meta?.version ? (
                <Badge tone="accent">{tr("versión ", "version ")}{policy.layer.meta.version}</Badge>
              ) : (
                <Badge>{tr("sin versión", "no version")}</Badge>
              )}
            </p>
            {policy.layer.meta?.description && <p>{policy.layer.meta.description}</p>}
            <p className="meta">
              {count(policy.layer.agents?.length ?? 0, tr("subagente", "subagent"), tr("subagentes", "subagents"))} ·{" "}
              {count(policy.layer.mcp?.length ?? 0, tr("servidor MCP", "MCP server"), tr("servidores MCP", "MCP servers"))} ·{" "}
              {count(policy.layer.skills?.length ?? 0, "skill", "skills")}
            </p>
            {locked.length > 0 && (
              <p>
                {tr("Fija estos ajustes de seguridad: ", "Sets these security settings: ")}<code>{locked.map(([k]) => k).join(", ")}</code>.
              </p>
            )}
            <details>
              <summary>{tr("Ver contenido", "View content")}</summary>
              <pre>{policy.text}</pre>
            </details>
            <div className="row-actions">
              <button type="button" onClick={() => onEdit("@policy")}>
                {tr("Editar política", "Edit policy")}
              </button>
            </div>
          </>
        )}
      </Section>

      {policy.layer && <PolicyHistory revision={policy.text} onChanged={() => { load(); onChanged(); }} />}
    </>
  );
}
