// Selector de entorno de la barra superior (docs/spec/21-windows-y-wsl.md, «Entornos»): solo
// aparece cuando hay más de uno («Windows · Ubuntu (WSL)»). Usa el menú accesible común.

import { useState } from "react";
import type { Environment } from "../env";
import { Icon } from "./Icon";
import { Menu } from "./Menus";
import type { MenuItem } from "./Menus";
import { tr } from "../i18n";

interface Props {
  environments: Environment[];
  current: string;
  /** Elegir otro entorno (quien lo usa decide si antes hay que confirmar). */
  onChoose: (id: string) => void;
}

export function EnvSwitch({ environments, current, onChoose }: Props) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  if (environments.length < 2) return null;
  const env = environments.find((e) => e.id === current) ?? environments[0];
  const items: MenuItem[] = [
    { kind: "heading", label: tr("Entorno", "Environment") },
    ...environments.map((e): MenuItem =>
      e.usable
        ? {
            kind: "radio",
            label: e.label,
            hint: e.error ? tr("no se pudo preparar", "could not be prepared") : undefined,
            checked: e.id === env.id,
            run: () => {
              if (e.id !== env.id) onChoose(e.id);
            },
          }
        : { kind: "item", label: e.label, hint: tr("necesita WSL 2", "needs WSL 2"), disabled: true, run: () => undefined },
    ),
  ];
  return (
    <>
      <button
        type="button"
        className="lz-btn"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        aria-label={tr(`Entorno: ${env.label}`, `Environment: ${env.label}`)}
        onClick={(e) => setAnchor(anchor ? null : e.currentTarget)}
      >
        <span className="lz-name">{env.label}</span>
        <Icon name="chev" />
      </button>
      {anchor && <Menu anchor={anchor} items={items} label={tr("Entorno", "Environment")} onClose={() => setAnchor(null)} />}
    </>
  );
}
