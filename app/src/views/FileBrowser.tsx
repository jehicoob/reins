// Explorador de solo lectura: árbol de carpetas a la izquierda y vista previa a la derecha.
// Ver docs/spec/13-explorador-y-subagentes.md.

import { useEffect, useMemo, useState } from "react";
import { api, errorText } from "../api";
import { CodeView, Markdown } from "../markdown";
import { Alert, Busy } from "../components";
import type { BrowseEntry, BrowseTree, FilePreview } from "../types";

/** Texto del botón según el sistema operativo. */
function revealLabel(): string {
  const platform = navigator.userAgent;
  if (/Mac/i.test(platform)) return "Mostrar en Finder";
  if (/Win/i.test(platform)) return "Mostrar en el Explorador";
  return "Abrir la carpeta";
}

function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

const depthOf = (path: string) => path.split("/").length - 1;
const parentOf = (path: string) => path.split("/").slice(0, -1).join("/");

/** Archivo que se abre primero: SKILL.md, luego cualquier .md y, si no, el primero. */
function firstFile(entries: BrowseEntry[]): string | null {
  const files = entries.filter((e) => !e.dir);
  return (
    files.find((e) => e.path === "SKILL.md")?.path ??
    files.find((e) => e.path.toLowerCase().endsWith(".md"))?.path ??
    files[0]?.path ??
    null
  );
}

export function FileBrowser({ root, title, onClose }: { root: string; title?: string; onClose: () => void }) {
  const [tree, setTree] = useState<BrowseTree | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());

  useEffect(() => {
    setTree(null);
    setError(null);
    api
      .browseTree(root)
      .then((t) => {
        setTree(t);
        setSelected(t.single_file ? "" : firstFile(t.entries));
      })
      .catch((err) => setError(errorText(err)));
  }, [root]);

  const visible = useMemo(() => {
    if (!tree || tree.single_file) return [];
    return tree.entries.filter((e) => {
      for (let p = parentOf(e.path); p; p = parentOf(p)) if (collapsed.has(p)) return false;
      return true;
    });
  }, [tree, collapsed]);

  const toggle = (path: string) =>
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });

  return (
    <div className="browser">
      <div className="browser-head">
        <div className="browser-title">
          {title && <strong>{title}</strong>}
          <code>{root}</code>
        </div>
        <div className="row-actions">
          <button type="button" onClick={() => api.revealPath(root).catch((err) => setError(errorText(err)))}>
            {revealLabel()}
          </button>
          <button type="button" onClick={onClose}>
            Cerrar
          </button>
        </div>
      </div>
      {error && <Alert tone="danger">{error}</Alert>}
      {!tree && !error && <Busy label="Leyendo archivos…" />}
      {tree && (
        <div className={tree.single_file ? "browser-body single" : "browser-body"}>
          {!tree.single_file && (
            <nav className="browser-tree" aria-label="Archivos">
              <ul>
                {visible.map((entry) => (
                  <li key={entry.path}>
                    <button
                      type="button"
                      className="tree-item"
                      style={{ paddingLeft: 8 + depthOf(entry.path) * 14 }}
                      aria-current={selected === entry.path ? "true" : undefined}
                      aria-expanded={entry.dir ? !collapsed.has(entry.path) : undefined}
                      disabled={entry.symlink}
                      title={entry.symlink ? "Enlace simbólico: no se recorre" : entry.path}
                      onClick={() => (entry.dir ? toggle(entry.path) : setSelected(entry.path))}
                    >
                      <span className={entry.dir ? "tree-icon folder" : "tree-icon file"} aria-hidden="true" />
                      <span className="tree-name">{entry.path.split("/").pop()}</span>
                      {!entry.dir && <span className="tree-size">{size(entry.size)}</span>}
                    </button>
                  </li>
                ))}
              </ul>
              {tree.truncated && <p className="meta">Hay más archivos de los que se muestran.</p>}
            </nav>
          )}
          <div className="browser-preview">
            {selected === null ? (
              <p className="muted">La carpeta está vacía.</p>
            ) : (
              <Preview root={root} relative={selected} />
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function Preview({ root, relative }: { root: string; relative: string }) {
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [raw, setRaw] = useState(false);

  useEffect(() => {
    setPreview(null);
    setError(null);
    setRaw(false);
    api
      .browsePreview(root, relative)
      .then(setPreview)
      .catch((err) => setError(errorText(err)));
  }, [root, relative]);

  if (error) return <Alert tone="danger">{error}</Alert>;
  if (!preview) return <Busy label="Abriendo…" />;
  const name = relative || root.split(/[\\/]/).pop() || root;
  const markdown = name.toLowerCase().endsWith(".md");

  return (
    <>
      <div className="preview-head">
        <code>{name}</code>
        <span className="muted">{size(preview.size)}</span>
        {markdown && preview.text !== null && (
          <button type="button" className="link-button" onClick={() => setRaw(!raw)}>
            {raw ? "Ver formateado" : "Ver texto original"}
          </button>
        )}
      </div>
      {preview.truncated && <Alert tone="info">El archivo es grande: se muestra solo el principio.</Alert>}
      {preview.text === null ? (
        <p className="muted">Archivo binario: no se puede mostrar como texto.</p>
      ) : markdown && !raw ? (
        <MarkdownPreview preview={preview} />
      ) : (
        <CodeView text={preview.text} name={name} />
      )}
    </>
  );
}

function MarkdownPreview({ preview }: { preview: FilePreview }) {
  const body = preview.body ?? preview.text ?? "";
  return (
    <>
      {preview.front && preview.front.length > 0 && (
        <dl className="front-card">
          {preview.front.map((field) => (
            <div key={field.key}>
              <dt>{field.key}</dt>
              <dd>{field.value || <span className="muted">(vacío)</span>}</dd>
            </div>
          ))}
        </dl>
      )}
      <Markdown text={body} />
    </>
  );
}
