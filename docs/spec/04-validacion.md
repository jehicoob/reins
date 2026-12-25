# 04 · Validación, plan y aplicación

## Estados

Reins distingue y nunca mezcla estos estados:

- **declarado:** está en una capa.
- **instalado:** Reins lo escribió y su contenido coincide con el registro.
- **verificado:** un cliente real lo cargó. En 0.1 solo se comprueba que el binario del
  provider responde a `--version`; la carga real queda como `not_run`.

## Validación estática

1. **Esquema** de cada capa (`02-perfil-harness.md`).
2. **Compatibilidad por provider:** cada elemento se valida contra cada provider de
   destino, no contra uno elegido. Un elemento que un provider no soporta produce un
   aviso para ese provider (por ejemplo, `delegation.enabled = false` en Claude).
3. **Delegación entre providers:** `claude_to_codex = true` exige la CLI `codex` y el
   plugin `codex-plugin-cc` instalado en Claude Code.
4. **Conflictos** con el sistema real: un destino que existe y no es de Reins.

Los resultados tienen nivel `error` (bloquea la aplicación) o `warning` (informa).

## Plan

`reins plan` calcula, sin escribir nada, la lista de operaciones:

| Operación | Significado |
|---|---|
| `create` | El destino no existe |
| `update` | El destino es de Reins y su contenido cambia |
| `unchanged` | El destino ya tiene el contenido esperado |
| `remove` | Reins lo instaló antes y ya no está declarado |
| `conflict` | El destino existe y no es de Reins, o fue modificado fuera de Reins (deriva) |

Con un solo `conflict` o un `error`, `apply` se niega a escribir.

### Resolver una deriva

Una deriva es un destino de Reins que cambió fuera de Reins (por ejemplo, un script que
sincroniza otra carpeta con `~/.claude`). Tras compararlo, la persona elige:

- **«Sustituir por la versión de Reins»** (`take_over`): Reins toma el contenido actual como punto
  de partida, sin escribir nada todavía. El plan pasa a mostrarlo como `update`, con su diferencia, y
  aplicar guarda el archivo en el respaldo antes de sobrescribirlo. Exige la huella de lo comparado:
  si el archivo cambió entretanto, no hace nada.
- **«Conservar el cambio»**, si el archivo se instala tal cual: lo del disco pasa a la pieza.
- **«Dejarlo y no gestionarlo»** (`forget`), si la pieza ya no se declara: se borra el registro de
  Reins y el archivo no se toca.

### Resolver un destino ajeno

Un destino que existe y nunca fue de Reins no es una deriva. Se incorpora con «Adoptar»
(`11-adopcion.md`), se sustituye con **«Usar la de Reins»** (`claim`, con huella, confirmación y
respaldo) o la pieza deja de instalarse en ese cliente. Un enlace de otro gestor nunca se sustituye.

Cada conflicto del plan lleva su motivo (`cause`): `changed`, `removal_changed`, `unmanaged` u
`other_manager`. Qué se ofrece en cada caso está en `24-resolucion-de-problemas.md`.

## Aplicación

1. Repite el plan y se detiene si hay conflictos o errores.
2. Copia cada archivo que va a modificar a `$REINS_HOME/backups/<marca-de-tiempo>/`.
3. Escribe cada archivo de forma atómica: archivo temporal y renombrado.
4. Actualiza `$REINS_HOME/state.json` con cada entrada que posee y su huella SHA-256.

## Reversión

`reins rollback` restaura el último respaldo y el estado anterior. Si un archivo
cambió después de la aplicación, la reversión lo informa como conflicto y no lo pisa.

## Propiedad

Reins solo modifica lo que registró como propio:

- archivos completos (subagentes) y enlaces (skills);
- entradas concretas de archivos compartidos (`mcpServers.<nombre>`,
  `[mcp_servers.<nombre>]`, `model`, `[agents] enabled`);
- el bloque delimitado de instrucciones.

Para valores simples guarda el valor anterior y lo restaura al quitarlos. Nunca edita a
través de un enlace simbólico: si `CLAUDE.md` o `AGENTS.md` lo es, el bloque de
instrucciones se marca como conflicto, porque ese archivo pertenece a otro gestor.
