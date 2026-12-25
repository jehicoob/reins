// Selector de entorno de la barra superior (docs/spec/21-windows-y-wsl.md, «Entornos»): solo
// aparece cuando hay más de uno («Windows · Ubuntu (WSL)»). Usa el menú accesible común.

import { useState } from "react";
import type { Environment } from "../env";
import { Icon } from "./Icon";
import { Menu } from "./Menus";
import type { MenuItem } from "./Menus";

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
    { kind: "heading", label: "Entorno" },
    ...environments.map((e): MenuItem =>
      e.usable
        ? {
            kind: "radio",
            label: e.label,
            hint: e.error ? "no se pudo preparar" : undefined,
            checked: e.id === env.id,
            run: () => {
              if (e.id !== env.id) onChoose(e.id);
            },
          }
        : { kind: "item", label: e.label, hint: "necesita WSL 2", disabled: true, run: () => undefined },
    ),
  ];
  return (
    <>
      <button
        type="button"
        className="lz-btn"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        aria-label={`Entorno: ${env.label}`}
        onClick={(e) => setAnchor(anchor ? null : e.currentTarget)}
      >
        <span className="lz-name">{env.label}</span>
        <Icon name="chev" />
      </button>
      {anchor && <Menu anchor={anchor} items={items} label="Entorno" onClose={() => setAnchor(null)} />}
    </>
  );
}
