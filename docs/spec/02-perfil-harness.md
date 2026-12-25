# 02 · Perfil de harness (formato de capa)

Cada capa es un archivo TOML con el mismo esquema. Reins combina las capas y traduce
el resultado al formato nativo de cada provider.

## Ubicación

| Capa | Ruta por defecto |
|---|---|
| Corporativa | `$REINS_HOME/corporate.toml` |
| Personal | `$REINS_HOME/personal.toml` |

`REINS_HOME` vale `~/.config/reins` si no está definida. Si una capa no existe se trata
como vacía.

## Esquema 1

```toml
schema = 1

# Providers a los que se aplica la configuración. Si se omite, se usan los detectados.
providers = ["claude", "codex"]

# Instrucciones comunes. Sin archivo base se escriben en un bloque delimitado de
# CLAUDE.md / AGENTS.md; con archivo base van aparte (~/.claude/rules/reins.md en Claude
# Code y developer_instructions en Codex).
instructions = """
Responde en español y valida antes de declarar algo terminado.
"""

# Archivo de instrucciones existente: CLAUDE.md y AGENTS.md pasan a apuntar a él. Si la
# política y el perfil tienen uno cada uno, se combinan (primero el de la política).
instructions_file = "/Users/yo/notas/AGENTS.md"

# Nombre y descripción del perfil (en la política, también `version`).
[meta]
name = "Personal"
description = "Mi configuración de trabajo"

# Orquestador (agente principal) por provider.
[orchestrator.claude]
model = "opus"

[orchestrator.codex]
model = "gpt-5.6"
effort = "high"

# Delegación del orquestador a subagentes.
[delegation]
enabled = true          # false: Reins no instala subagentes y desactiva los de Codex
claude_to_codex = false # true: exige el plugin oficial codex-plugin-cc y la CLI de Codex

# Subagentes. `providers` limita dónde se instala; por defecto, en todos.
[[agents]]
name = "reviewer"
description = "Revisa diffs antes de un commit. Úsalo cuando haya cambios listos."
instructions = """
Revisa el diff buscando errores de lógica. No edites archivos.
"""
providers = ["claude", "codex"]

[agents.models.claude]
model = "sonnet"

[agents.models.codex]
model = "gpt-5.6-luna"
effort = "medium"

# Campos nativos adicionales por cliente que se añaden al archivo generado, por ejemplo
# limitar herramientas en Claude Code o el sandbox en Codex.
[agents.extra.claude]
tools = "Read, Grep, Glob"

[agents.extra.codex]
sandbox_mode = "read-only"

# Subagente instalado desde sus archivos nativos tal cual (tienen prioridad sobre el resto
# de campos para ese cliente; su descripción se cambia en el archivo, no aquí).
[[agents]]
name = "ui-designer"
description = "Diseño de interfaz."

[agents.files]
claude = "/Users/yo/agentes/claude/ui-designer.md"
codex = "/Users/yo/agentes/codex/ui-designer.toml"

# Servidores MCP: stdio o http. Las credenciales se referencian por nombre de variable.
[[mcp]]
name = "context7"
type = "http"
url = "https://mcp.context7.com/mcp"
bearer_env = "CONTEXT7_API_KEY"

# Cabeceras http cuyo valor sale de una variable. En stdio, `env` da valores literales
# (nunca secretos).
[mcp.header_env]
"X-Api-Key" = "CONTEXT7_API_KEY"

[[mcp]]
name = "engram"
type = "stdio"
command = "/opt/homebrew/bin/engram"
args = ["mcp", "--tools=agent"]
env_vars = []          # variables que se pasan tal cual desde el entorno
enabled = true
providers = ["claude"] # por defecto, en todos

# Campos nativos extra por cliente, como el tiempo de arranque en Codex.
[mcp.extra.codex]
startup_timeout_sec = 20.0

# Skills: carpeta con un SKILL.md cuyo `name` coincide con el de la entrada. Sin `path`,
# se busca en la biblioteca de Reins. `providers` limita dónde se instala.
[[skills]]
name = "pytest-skill"
path = "/Users/yo/skills/pytest-skill"
providers = ["claude"]

# Hooks: evento nativo, filtro opcional, comando y tiempo máximo. Sin `providers`, se
# instalan en todos los clientes que admiten el evento.
[[hooks]]
name = "fmt-on-save"
event = "PostToolUse"
matcher = "Edit|Write"
command = "~/bin/fmt.sh"
timeout = 30
providers = ["claude"]

# Variables de entorno que necesita la configuración: solo el nombre, nunca el valor.
[[env]]
name = "CONTEXT7_API_KEY"
description = "Clave de Context7 (https://context7.com)"
required = true

# Seguridad al importar (en la política, los campos definidos quedan bloqueados).
[security]
level = "standard"      # strict | standard | permissive
allow_scripts = false
allow_network = false
allowed_domains = ["api.github.com"]
agent_review = false
reviewer = "claude"

# Lo que los clientes envían a sus fabricantes. Solo cuenta `true` y basta con que una capa lo
# pida. Ver 23-importacion-segura.md.
[privacy]
disable_telemetry = true
disable_reports = true
disable_nonessential_traffic = true   # solo Claude Code; también corta sus actualizaciones

# Reglas del asistente de Reins (no se traducen a los clientes). Ver 18-reglas-asistente.md.
[assistant]
check_security = true

[assistant.permissions]
apply = false

[assistant.guarantees]
confirm = true

[[assistant.rules]]
name = "sin-red-sin-revision"
text = "No propongas skills que usen la red sin decir a qué dominios llaman."
```

## Esquema 2: composición (2026-12)

Desde `19-perfiles-modulares.md`, un perfil (personal o corporativo) es una **composición**:
nombra piezas del catálogo (`~/.config/reins/catalog/` o el del corporativo) y declara cómo
se conectan. Lo que define cada pieza (instrucciones de un subagente, URL de un MCP, comando
de un hook) vive en el catálogo, no en el perfil. Reins convierte a este formato todo perfil
del esquema 1 que guarda o migra.

```toml
schema = 2
providers = ["claude", "codex"]

[meta]
name = "Orquestador Opus"

[orchestrator]
instructions = ["agents"]            # bloques de catalog/instructions/, en orden
inline_instructions = "Responde en español."
skills = ["pdf", { name = "solo-claude", providers = ["claude"] }]
mcp = ["context7", "engram"]         # para todos
hooks = ["fmt-on-save"]
delegates = ["ui-designer"]          # en quién delega; ausente, no se gestiona
[orchestrator.models.claude]
model = "opus"

[agents.ui-designer]                 # subagente usado y sus conexiones
skills = ["ui-design"]               # precargadas
mcp = [{ name = "stitch", codex = "skip" }]  # fuera del orquestador: solo suyo
hooks = []
delegates = ["browser-tester"]       # vacío: no delega
providers = ["claude"]
[agents.ui-designer.models.claude]   # sustituye al modelo de la pieza
model = "sonnet"

[agents.security]
from = "corporate"                   # pieza del corporativo activo

[delegation]
enabled = true
claude_to_codex = false
```

- Una pieza que solo aparece en un subagente es exclusiva de él. `codex = "global" | "skip"`
  dice qué hacer en Codex con un MCP exclusivo, porque Codex no lo admite.
- `[security]`, `[privacy]`, `[[env]]` y `[assistant]` son iguales que en el esquema 1.
- Piezas del catálogo:
  - subagente: `agents/<n>/agent.toml`, con description, instructions, `[models.*]`,
    `[extra.*]` y `[contract]`; si tiene archivos nativos, también `claude.md` y
    `codex.toml`;
  - MCP: `mcp/<n>.toml`;
  - hook: `hooks/<n>/hook.toml`, con `{dir}` para sus scripts;
  - instrucciones: `instructions/<n>.md`;
  - skill: `skills/<n>/`.

  Ninguna pieza declara `name`: sale del archivo.

## Reglas de validación

- `schema` debe ser `1`. Los campos desconocidos son un error, para detectar erratas.
- Nombres (`agents`, `mcp`, `skills`, `hooks`) en kebab-case: `^[a-z0-9]+(-[a-z0-9]+)*$`,
  únicos dentro de su tipo y su capa.
- `providers` existe en subagentes, MCP, skills y hooks; vacío o ausente significa todos.
- Hook: `event` admitido por al menos un cliente de destino (Claude Code admite 34
  eventos, entre ellos `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
  `Stop`, `SubagentStop`; Codex admite 14: `SessionStart`, `SessionEnd`, `SubagentStart`,
  `PreToolUse`, `PermissionRequest`, `PostToolUse`, `PreModelRequest`,
  `PostModelRequest`, `PreCompact`, `PostCompact`, `UserPromptSubmit`, `SubagentStop`,
  `Stop` e `Interrupt`); `command` no vacío.
- `providers` solo admite `claude` y `codex`.
- Subagente: `description` e `instructions` no vacías. Un modelo omitido significa
  `inherit` en Claude y el modelo del orquestador en Codex. Con `[agents.files]`, el archivo
  nativo se instala tal cual: la descripción que muestra Reins y la que usa para detectar
  solapes es la de ese archivo (primero el de Claude Code), no la copia de la capa.
- `effort` admite `low`, `medium`, `high`, `xhigh` y `max`.
- MCP `http`: `url` con `https://`; `bearer_env` opcional. MCP `stdio`: `command` no
  vacío. Los nombres de variable cumplen `^[A-Za-z_][A-Za-z0-9_]*$`.
- Reglas del asistente: `name` en kebab-case y único, `text` no vacío y de 500
  caracteres como máximo (ver `18-reglas-asistente.md`).
- Skill: la carpeta existe y su `SKILL.md` empieza con frontmatter que contiene `name`
  (igual al de la entrada) y `description`.
