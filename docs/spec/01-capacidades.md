# 01 · Capacidades por provider

Matriz de lo que Reins puede leer y escribir en cada cliente. Fuentes consultadas el
2026-11-29: documentación oficial de Claude Code (`code.claude.com/docs`) y de Codex
(`learn.chatgpt.com`, destino actual de `developers.openai.com/codex`), más los
adaptadores ya verificados del instalador anterior y de `ai-workbench`.

Leyenda: **E** = Reins lo escribe en 0.1 · **L** = solo lo lee (inventario) ·
**—** = no existe en ese provider · **X** = existe, pero queda fuera de 0.1.

## Ámbito de usuario

| Elemento | Claude Code | Codex | Notas |
|---|---|---|---|
| Instrucciones globales | E · `~/.claude/CLAUDE.md` | E · `~/.codex/AGENTS.md` | Bloque delimitado; nunca a través de un enlace simbólico |
| Modelo principal | E · `model` en `~/.claude/settings.json` | E · `model` en `~/.codex/config.toml` | |
| Esfuerzo de razonamiento | — (por subagente: `effort`) | E · `model_reasoning_effort` | |
| Subagentes | E · `~/.claude/agents/<nombre>.md` | E · `~/.codex/agents/<nombre>.toml` | Ver tabla de campos |
| Activar/desactivar delegación | — (sin forma documentada para todo) | E · `[agents] enabled` | Claude: Reins solo omite sus subagentes |
| Skills | E · enlace en `~/.claude/skills/<nombre>` | E · enlace en `~/.agents/skills/<nombre>` | Codex exige `name` y `description` |
| Servidores MCP | E · `mcpServers` en `~/.claude.json` | E · `[mcp_servers.<nombre>]` | Bearer, cabeceras y entorno por variable, entorno literal no secreto, `enabled`, cliente y campos propios |
| Hooks | E · elementos propios en `hooks.<evento>` de `settings.json` | E · elementos propios en `~/.codex/hooks.json` | Convive con los hooks ajenos (desde 0.3) |
| Plugins | L · `~/.claude/plugins/installed_plugins.json` | X | Codex no documenta su registro en disco |
| Configuración gestionada | L · `managed-settings.json` | L · `requirements.toml` | Ver `03-capas-precedencia.md` |

## Campos de subagente

| Concepto en Reins | Claude Code (frontmatter) | Codex (TOML) |
|---|---|---|
| `name` | `name` | `name` |
| `description` (cuándo delegar) | `description` | `description` |
| `instructions` | cuerpo del Markdown | `developer_instructions` (obligatorio) |
| `model` | `model`: alias (`sonnet`, `opus`, `haiku`, `fable`), ID completo o `inherit` | `model` |
| `effort` | `effort`: `low`…`max` | `model_reasoning_effort` |
| `tools` | `tools` (lista) | — (Codex reduce capacidades con `features.*`; fuera de 0.1) |

## Delegación entre providers

- **Claude Code → Codex:** posible mediante el plugin oficial de OpenAI
  `codex-plugin-cc`, que usa la CLI de Codex instalada. En 0.1, Reins **detecta** si el
  plugin y la CLI están presentes y lo informa; no instala plugins.
- **Codex → Claude Code:** sin mecanismo oficial conocido. Fuera de alcance.

## Detección de clientes

Un cliente está **detectado** si existe su ejecutable (`claude`, `codex`) en el `PATH` de
búsqueda o su carpeta de configuración. Aplicar solo necesita la carpeta; el asistente,
«Probar» y la revisión de skills necesitan además el ejecutable.

Una aplicación abierta desde el Dock o el Finder no hereda el `PATH` de la terminal: launchd
le da solo `/usr/bin:/bin:/usr/sbin:/sbin`, sin `~/.local/bin`, Homebrew ni gestores de
versiones. Por eso, al arrancar en macOS y Linux, la aplicación de escritorio calcula su `PATH`
de búsqueda en este orden y sin duplicados:

1. El `PATH` de la shell de inicio del usuario (`$SHELL -ilc`), con un límite de 3 s. Si
   la shell no responde a tiempo, se descarta.
2. El `PATH` del propio proceso.
3. Las carpetas habituales `~/.local/bin`, `/opt/homebrew/bin` y `/usr/local/bin`.

Ese `PATH` se usa para localizar los ejecutables y se pasa a los procesos que lanza Reins:
un agente que es un script de Node necesita encontrar `node`.

Del mismo arranque se toma el **entorno de la shell de inicio** (`env -0`), que Reins pasa a
los agentes que lanza: el asistente, «Probar» y la revisión de skills se comportan como si el
cliente se abriera desde la terminal, y sus MCP encuentran los tokens que carga la shell.
Esos nombres cuentan además como «definidos» al comprobar las variables que faltan. Los
valores solo viven en memoria: Reins nunca los muestra, los guarda ni los escribe en
registros. El CLI usa el entorno de la terminal desde la que se ejecuta.

## Rutas de configuración gestionada (solo lectura)

| Provider | macOS | Linux / WSL | Windows |
|---|---|---|---|
| Claude Code | `/Library/Application Support/ClaudeCode/managed-settings.json` | `/etc/claude-code/managed-settings.json` | `C:\Program Files\ClaudeCode\managed-settings.json` |
| Codex | `/etc/codex/requirements.toml` | `/etc/codex/requirements.toml` | `%ProgramData%\OpenAI\Codex\requirements.toml` |

## Limitaciones conocidas

- Claude Code no documenta una regla que desactive **toda** la delegación. Reins no
  inventa una: lo declara como limitación.
- Que la clave raíz `mcpServers` de `~/.claude.json` sea el ámbito de usuario coincide
  con el comportamiento verificado por `ai-workbench`, aunque la documentación no lo
  diga de forma literal.
- Las variables `CLAUDE_CONFIG_DIR` y `CODEX_HOME` cambian las rutas. Reins las respeta
  al detectar las carpetas.
