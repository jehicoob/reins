// Inventario: lo instalado en cada provider y quién lo gestiona.

import { providerName } from "../api";
import { Alert, Badge, Section } from "../components";
import type { Inventory as ProviderInventory, InventoryItem } from "../types";
import { tr } from "../i18n";

function ItemList({ items }: { items: InventoryItem[] }) {
  if (items.length === 0) return <span className="muted">{tr("ninguno", "none")}</span>;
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
  if (names.length === 0) return <span className="muted">{tr("ninguno", "none")}</span>;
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
              {tr("Hay configuración gestionada del sistema en ", "There is system-managed configuration in ")}<code>{inv.managed_config}</code>{tr("; prevalece sobre la de usuario.", "; it takes precedence over the user's.")}
            </Alert>
          )}
          <dl className="facts wide">
            <dt>{tr("Modelo principal", "Main model")}</dt>
            <dd>{inv.model ?? <span className="muted">{tr("sin definir", "not defined")}</span>}</dd>
            {inv.delegation_enabled !== null && (
              <>
                <dt>{tr("Delegación", "Delegation")}</dt>
                <dd>{inv.delegation_enabled ? tr("activada", "on") : tr("desactivada", "off")}</dd>
              </>
            )}
            <dt>{tr("Subagentes (", "Subagents (")}{inv.agents.length})</dt>
            <dd>
              <ItemList items={inv.agents} />
            </dd>
            <dt>{tr("Servidores MCP (", "MCP servers (")}{inv.mcp.length})</dt>
            <dd>
              <ItemList items={inv.mcp} />
            </dd>
            <dt>Skills ({inv.skills.length})</dt>
            <dd>
              <details>
                <summary>{tr("Ver lista", "View list")}</summary>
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
