// Inventario: lo instalado en cada provider y quién lo gestiona.

import { providerName } from "../api";
import { Alert, Badge, Section } from "../components";
import type { Inventory as ProviderInventory, InventoryItem } from "../types";

function ItemList({ items }: { items: InventoryItem[] }) {
  if (items.length === 0) return <span className="muted">ninguno</span>;
  return (
    <ul className="chips">
      {items.map((item) => (
        <li key={item.path + item.name} title={item.path}>
          {item.name}
          {item.owner === "reins" && <Badge tone="accent">Reins</Badge>}
        </li>
      ))}
    </ul>
  );
}

function Names({ names }: { names: string[] }) {
  if (names.length === 0) return <span className="muted">ninguno</span>;
  return (
    <ul className="chips">
      {names.map((name) => (
        <li key={name}>{name}</li>
      ))}
    </ul>
  );
}

export function Inventory({ inventories }: { inventories: ProviderInventory[] }) {
  return (
    <>
      {inventories.map((inv) => (
        <Section key={inv.provider} title={providerName[inv.provider]}>
          {inv.problems.map((p) => (
            <Alert key={p} tone="warning">
              {p}
            </Alert>
          ))}
          {inv.managed_config && (
            <Alert tone="info">
              Hay configuración gestionada del sistema en <code>{inv.managed_config}</code>; prevalece sobre la de usuario.
            </Alert>
          )}
          <dl className="facts wide">
            <dt>Modelo principal</dt>
            <dd>{inv.model ?? <span className="muted">sin definir</span>}</dd>
            {inv.delegation_enabled !== null && (
              <>
                <dt>Delegación</dt>
                <dd>{inv.delegation_enabled ? "activada" : "desactivada"}</dd>
              </>
            )}
            <dt>Subagentes ({inv.agents.length})</dt>
            <dd>
              <ItemList items={inv.agents} />
            </dd>
            <dt>Servidores MCP ({inv.mcp.length})</dt>
            <dd>
              <ItemList items={inv.mcp} />
            </dd>
            <dt>Skills ({inv.skills.length})</dt>
            <dd>
              <details>
                <summary>Ver lista</summary>
                <ItemList items={inv.skills} />
              </details>
            </dd>
            <dt>Hooks ({inv.hooks.length})</dt>
            <dd>
              <Names names={inv.hooks} />
            </dd>
            <dt>Plugins ({inv.plugins.length})</dt>
            <dd>
              <Names names={inv.plugins} />
            </dd>
          </dl>
        </Section>
      ))}
    </>
  );
}
