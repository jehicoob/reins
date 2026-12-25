# 11 · Adopción de la configuración existente

Permite empezar a usar Reins sin rehacer nada: lee lo que ya tienen Claude Code y Codex,
propone a qué capa va cada elemento y **toma el control sin reescribir**.

## Qué se descubre

| Elemento | Origen | Cómo se adopta |
|---|---|---|
| MCP | `~/.claude.json`, `config.toml` | Se fusiona por nombre; se conservan cabeceras por variable, entorno literal no secreto, `enabled` y campos propios (`startup_timeout_sec`…) |
| Subagentes | `~/.claude/agents`, `~/.codex/agents` | Como **archivos nativos**: copia literal en la biblioteca, sin perder ningún campo |
| Skills | `~/.claude/skills`, `~/.agents/skills` | Enlaces: se referencia su carpeta externa. Carpetas propias: se copian a la biblioteca y pasan la validación |
| Hooks | `settings.json`, `hooks.json` | Solo si su forma coincide exactamente con la que genera Reins; por defecto no se adoptan, porque suelen instalarlos otras aplicaciones |
| Instrucciones | `CLAUDE.md`, `AGENTS.md` | Si son enlaces al mismo archivo, se adopta como `instructions_file` |
| Modelo | `settings.json`, `config.toml` | Orquestador por cliente |
| Variables | `.env` que carga la shell | Pasa a ser el almacén |

## Destinos

Cada elemento va al **perfil personal**, a la **política corporativa** o se **ignora**.
Un prefijo (por ejemplo `acme-`) propone la capa corporativa por nombre. Lo desactivado
o lo que no se puede representar sin pérdida se propone como «ignorar».

## Tomar el control

Tras guardar las capas, Reins calcula los destinos de lo adoptado y registra en
`state.json` la huella de lo que ya está instalado. El plan siguiente los muestra «sin
cambios» (o como actualización con respaldo si el formato difiere), nunca como conflicto.
La adopción no escribe en los archivos de los clientes.

## Adoptar un solo elemento

Desde un destino ajeno que choca con una pieza del perfil, «Usar la que ya existe» abre la adopción
con ese elemento y nada más, y enseña la diferencia con la pieza que se reemplaza en el catálogo.

## Hooks gestionados

Reins escribe sus hooks como **elementos propios dentro de las listas** `hooks.<evento>`
de `settings.json` (Claude) y `hooks.json` (Codex), identificados por su huella. Convive
con los hooks de otras herramientas: los conserva, reemplaza los suyos en su sitio y
elimina solo los que dejan de declararse.
