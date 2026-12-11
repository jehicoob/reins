// Perfiles personales y política corporativa: crear, activar, exportar e importar.

import { open, save } from "../dialogs";
import { useCallback, useEffect, useState } from "react";
import { Menu } from "../pickers";
import { api, errorText } from "../api";
import { Alert, Badge, Busy, Empty, Section, TextField, count } from "../components";
import type { BundleImport, BundleInfo, PolicyDetail, ProfileSummary } from "../types";
import { PolicyHistory } from "./PolicyHistory";
import { BundleSummary } from "./reports";

type Feedback = { tone: "success" | "danger" | "warning"; text: string } | null;

const BUNDLE_FILTER = [{ name: "Paquete de Reins", extensions: ["reins"] }];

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
      return [`Paquete guardado en ${report.file}.`, ...report.warnings].join(" ");
    });
  }

  if (error) return <Alert tone="danger">No se pudieron leer los perfiles: {error}</Alert>;
  if (!profiles || !policy) return <Busy label="Leyendo perfiles…" />;

  const locked = policy.layer?.security ? Object.entries(policy.layer.security).filter(([, v]) => v != null) : [];

  return (
    <>
      <Section
        title="Perfiles"
        actions={
          <button type="button" onClick={importBundle} disabled={busy !== null}>
            {busy === "import" ? "Importando…" : "Importar paquete .reins"}
          </button>
        }
      >
        <p className="lead">
          Un perfil reúne instrucciones, modelos, subagentes, MCP y skills. Solo uno está activo; activarlo no cambia nada
          hasta que apliques en «Cambios».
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
              return `Perfil «${name}» creado (${id}).`;
            });
          }}
        >
          <TextField label="Nuevo perfil" value={newName} onChange={setNewName} placeholder="Por ejemplo: Trabajo Acme" />
          <button type="submit" className="primary" disabled={!newName.trim() || busy !== null}>
            Crear
          </button>
        </form>

        {feedback && <Alert tone={feedback.tone}>{feedback.text}</Alert>}
        {imported?.kind === "profile" && <BundleSummary result={imported} />}

        {profiles.length === 0 ? (
          <Empty>Todavía no hay perfiles. Crea uno o importa un paquete.</Empty>
        ) : (
          <ul className="rows">
            {[...profiles].sort((a, b) => Number(b.active) - Number(a.active)).map((p) => (
              <li key={p.id} className="row">
                {p.active ? <Badge tone="success">activo</Badge> : <Badge>inactivo</Badge>}
                <div className="row-body">
                  <div className="row-title">
                    {p.name} <span className="muted">· {p.id}</span>
                  </div>
                  {p.description && <p>{p.description}</p>}
                  <p className="meta">
                    {count(p.agents, "subagente", "subagentes")} · {count(p.mcp, "servidor MCP", "servidores MCP")} ·{" "}
                    {count(p.skills, "skill", "skills")}
                  </p>
                  {p.problem && <Alert tone="warning">{p.problem}</Alert>}
                  <div className="row-actions">
                    <button type="button" className="primary" onClick={() => onEdit(p.id)} disabled={p.problem !== null}>
                      Editar
                    </button>
                    <Menu
                      items={[
                        ...(!p.active
                          ? [
                              {
                                label: "Activar",
                                disabled: busy !== null || p.problem !== null,
                                onClick: () =>
                                  run("activate", async () => {
                                    await api.activateProfile(p.id);
                                    return `«${p.name}» es ahora el perfil activo. Revisa «Cambios» para aplicarlo.`;
                                  }),
                              },
                            ]
                          : []),
                        {
                          label: "Duplicar",
                          disabled: busy !== null,
                          onClick: () =>
                            run("copy", async () => {
                              const id = await api.createProfile(`${p.name} (copia)`, p.id);
                              return `Copia creada (${id}).`;
                            }),
                        },
                        { label: "Exportar…", disabled: busy !== null, onClick: () => exportTo(p.id, (f) => api.exportProfile(p.id, f)) },
                        ...(!p.active ? [{ label: "Eliminar…", danger: true, onClick: () => setConfirmDelete(p.id) }] : []),
                      ]}
                    />
                    {!p.active &&
                      confirmDelete === p.id && (
                        <>
                          <button type="button" onClick={() => setConfirmDelete(null)}>
                            Cancelar
                          </button>
                          <button
                            type="button"
                            className="danger"
                            autoFocus
                            onClick={() => {
                              setConfirmDelete(null);
                              run("delete", async () => {
                                await api.deleteProfile(p.id);
                                return `Perfil «${p.name}» eliminado.`;
                              });
                            }}
                          >
                            Confirmar eliminación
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
        title="Política corporativa"
        actions={
          <>
            <button type="button" onClick={importBundle} disabled={busy !== null}>
              Importar política
            </button>
            {policy.layer && (
              <button type="button" disabled={busy !== null} onClick={() => exportTo("politica", api.exportPolicy)}>
                Exportar
              </button>
            )}
          </>
        }
      >
        {downgrade && (
          <Alert tone="warning">
            <strong>
              El paquete trae la versión {downgrade.info.version} de «{downgrade.info.name ?? "la política"}», anterior a
              la activa ({downgrade.info.current_version}).
            </strong>
            <p>Si continúas, reemplazará la política actual. La versión actual queda guardada en el historial.</p>
            <div className="row-actions">
              <button type="button" onClick={() => setDowngrade(null)}>
                Cancelar
              </button>
              <button type="button" className="danger" onClick={confirmDowngrade}>
                Importar de todos modos
              </button>
            </div>
          </Alert>
        )}
        {imported?.kind === "policy" && <BundleSummary result={imported} />}
        {!policy.layer ? (
          <>
            <p>
              No hay política corporativa. Si tu empresa te entrega un paquete <code>.reins</code> de tipo política, impórtalo aquí:
              siempre estará activa y prevalecerá sobre tu perfil. Si eres quien la administra, créala y edítala en «Editor».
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
                  return `Política «${name}» creada. Edítala en «Editor».`;
                });
              }}
            >
              <TextField label="Crear política" value={policyDraft} onChange={setPolicyDraft} placeholder="Por ejemplo: Acme" />
              <button type="submit" disabled={!policyDraft.trim() || busy !== null}>
                Crear
              </button>
            </form>
          </>
        ) : (
          <>
            <p className="row-title">
              {policy.layer.meta?.name ?? "Política corporativa"}{" "}
              {policy.layer.meta?.version ? (
                <Badge tone="accent">versión {policy.layer.meta.version}</Badge>
              ) : (
                <Badge>sin versión</Badge>
              )}
            </p>
            {policy.layer.meta?.description && <p>{policy.layer.meta.description}</p>}
            <p className="meta">
              {count(policy.layer.agents?.length ?? 0, "subagente", "subagentes")} ·{" "}
              {count(policy.layer.mcp?.length ?? 0, "servidor MCP", "servidores MCP")} ·{" "}
              {count(policy.layer.skills?.length ?? 0, "skill", "skills")}
            </p>
            {locked.length > 0 && (
              <p>
                Fija estos ajustes de seguridad: <code>{locked.map(([k]) => k).join(", ")}</code>.
              </p>
            )}
            <details>
              <summary>Ver contenido</summary>
              <pre>{policy.text}</pre>
            </details>
            <div className="row-actions">
              <button type="button" onClick={() => onEdit("@policy")}>
                Editar política
              </button>
            </div>
          </>
        )}
      </Section>

      {policy.layer && <PolicyHistory revision={policy.text} onChanged={() => { load(); onChanged(); }} />}
    </>
  );
}
