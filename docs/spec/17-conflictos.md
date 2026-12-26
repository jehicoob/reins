# 17 · Conflictos e interferencias

Pregunta que responde: ¿cómo sabe una persona que una skill, un hook, un subagente, un MCP
o las instrucciones van a pisarse o a romper otra pieza antes de aplicar?

El núcleo detecta los conflictos **estructurales** de forma determinista (este documento).
Los **semánticos** (dos instrucciones que se contradicen, una skill que cambia el
comportamiento de otra) los analiza el asistente con el contexto que le da Reins
(`09-asistente.md`). Ninguna detección bloquea: informa, explica y propone cómo resolver.

## Tipos

| Id | Qué detecta | Regla | Ejemplo de mensaje |
|---|---|---|---|
| `overlap` | Dos skills, o una skill y un subagente, que compiten por las mismas tareas | Sus descripciones comparten al menos la mitad de las palabras significativas de la más corta (mínimo 2 palabras; se ignoran palabras de menos de 4 letras y las vacías) y se instalan en algún cliente común | «pr-security-check y reviewer se solapan: los dos “revisan diffs”» |
| `hook-event` | El mismo comando registrado en dos hooks: se ejecuta dos veces | Mismo comando, cliente y evento, y filtros que se cruzan (sin filtro equivale a todos; los filtros se comparan como listas separadas por `\|`). Uno de los dos puede ser ajeno a Reins (leído de `~/.claude/settings.json` o `~/.codex/hooks.json`) | «fmt-on-save y un hook ajeno ejecutan el mismo comando en Claude Code» |
| `mcp-duplicate` | Dos servidores MCP que exponen lo mismo con nombres distintos | Misma URL, o mismo comando y argumentos | «context7 y docs apuntan al mismo servidor» |
| `delegation-target` | La delegación está activada pero no tiene a quién delegar | Delegación activa y ningún subagente instalado en ese cliente; o `claude_to_codex` activo sin el plugin de Codex | «La delegación está activada en Codex, pero no tiene subagentes» |
| `name-clash` | Un subagente y una skill con el mismo nombre en un cliente | Mismo nombre normalizado (sin distinguir `_` de `-`) | «reviewer es a la vez skill y subagente» |

## Hooks que comparten evento

Dos hooks **distintos** en el mismo evento no son un conflicto: los clientes admiten varios
por evento. Van aparte, en `Status.hook_companions` (los dos hooks, el cliente, el evento y
los comandos del segundo), y se muestran sin alerta en la pieza: «Junto a». Así
los hooks ajenos se siguen viendo en el lienzo y un aviso amarillo siempre es un problema.

## Forma del resultado

```json
{
  "kind": "hook-event",
  "subjects": ["hook:fmt-on-save", "foreign-hook:PostToolUse"],
  "providers": ["claude"],
  "message": "fmt-on-save y un hook ajeno a Reins ejecutan el mismo comando en Claude Code (PostToolUse): se repite cada vez.",
  "hint": "Deja solo uno de los dos.",
  "detail": ["comando: ~/bin/fmt.sh"]
}
```

- `subjects` usa los identificadores de nodo de `16-lienzo.md` (`agent:<n>`,
  `skill:<n>`, `hook:<n>`, `mcp:<n>`), más `foreign-hook:<evento>` para hooks ajenos.
- `detail` da la evidencia (palabras compartidas, filtros, comandos) sin secretos: solo
  nombres de variables, nunca sus valores.

## Dónde aparecen

- `reins status` y la interfaz los incluyen en el estado (`Status.conflicts`); el lienzo
  marca los nodos implicados y dibuja una arista de conflicto con su frase.
- `reins conflicts [--json]` los lista.
- El análisis de cada propuesta del asistente separa los que **resuelve**, los que
  **introduce** y los que **siguen** (`09-asistente.md`).
- En la vista del conflicto, en la pieza y en «Clientes y avisos» se ofrece lo mismo: «Resolver con
  el asistente» y abrir cada pieza gestionada (`24-resolucion-de-problemas.md`).
