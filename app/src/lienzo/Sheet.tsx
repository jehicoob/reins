// Hojas modales (`<dialog>` nativo con showModal): alojan las vistas de gestión. Contienen el
// foco, atenúan el lienzo y devuelven el foco a quien las abrió al cerrar (shape §6).

import { useEffect, useRef } from "react";
import type { ReactNode } from "react";
import { Icon } from "./Icon";
import { tr } from "../i18n";

interface Props {
  title: string;
  meta?: string;
  size?: "form" | "list" | "editor";
  onClose: () => void;
  children: ReactNode;
}

export function Sheet({ title, meta, size = "form", onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    const el = dialog.current;
    if (!el) return;
    const opener = document.activeElement as HTMLElement | null;
    if (!el.open) el.showModal();
    heading.current?.focus({ preventScroll: true });
    return () => {
      if (el.open) el.close();
      if (opener && document.contains(opener)) opener.focus({ preventScroll: true });
    };
  }, []);

  return (
    <dialog
      ref={dialog}
      className={size === "form" ? "lz-sheet" : `lz-sheet ${size}`}
      aria-labelledby="lz-sheet-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        // Pulsar en el fondo (fuera de la caja) cierra la hoja.
        if (e.target === dialog.current) onClose();
      }}
    >
      <div className="lz-sheet-head">
        <h2 id="lz-sheet-title" ref={heading} tabIndex={-1}>
          {title}
        </h2>
        {meta && <span className="meta">{meta}</span>}
        <button type="button" className="lz-btn icon" aria-label={tr("Cerrar", "Close")} onClick={onClose}>
          <Icon name="x" />
        </button>
      </div>
      <div className="lz-sheet-body">{children}</div>
    </dialog>
  );
}
