# 18 · Reglas del asistente

Pregunta que responde: ¿cómo personaliza una persona (o la política de su equipo) lo que
el asistente comprueba y cómo propone los cambios?

## Esquema

Sección opcional `[assistant]` en un perfil o en la política:

```toml
[assistant]
agent = "claude"          # agente por defecto: claude | codex
web = true                # puede leer enlaces y buscar (solo lectura)
check_security = true     # analiza la seguridad de cada propuesta
check_conflicts = true    # analiza conflictos de cada propuesta

[assistant.permissions]   # qué puede cambiar (ver «Permisos»)
apply = true

[assistant.guarantees]    # garantías configurables (ver «Garantías»)
confirm = true

[[assistant.rules]]
name = "sin-red-sin-revision"
text = "No propongas skills que usen la red sin explicarme a qué dominios llaman."

[[assistant.rules]]
name = "modelos-baratos"
text = "Para subagentes de revisión, prefiere modelos rápidos."
enabled = false
```

- `name` en kebab-case y único; `text` no vacío (como máximo 500 caracteres).
- `enabled` ausente equivale a `true`.
- Reins no traduce esta sección a Claude Code ni a Codex: solo la usa el asistente.

## Precedencia

Como el resto de capas (`03-capas-precedencia.md`):

- Los ajustes (`agent`, `web`, `check_security`, `check_conflicts`, cada permiso y cada
  garantía) que define la política **ganan** y quedan bloqueados en el perfil.
- Las reglas de la política se aplican siempre y **no se pueden desactivar ni reescribir**
  desde el perfil. Una regla personal con el mismo `name` se descarta y se registra como
  valor anulado.
- Las reglas personales se añaden después de las de la política.
- Valores por defecto: `web = false`, `check_security = true`, `check_conflicts = true`,
  agente: el último usado o el primero detectado.

## Permisos: qué puede cambiar (2026-12)

El asistente puede proponer cambios en todo lo que gestiona Reins. Cada área se activa o
desactiva en `[assistant.permissions]`:

```toml
[assistant.permissions]
profile = true        # el perfil o la política en discusión (TOML), incluidas variables declaradas
skills = true         # archivos de las skills de la configuración
agent_files = true    # archivos nativos de los subagentes con `files`
instructions = true   # archivo base de instrucciones (`instructions_file`)
hook_scripts = true   # scripts a los que apuntan los hooks
library = true        # importar, aprobar o rechazar la cuarentena y quitar skills
profiles = true       # crear, activar y borrar perfiles; restaurar versiones de la política
security = false      # ajustes de seguridad (`settings.toml`)
apply = false         # aplicar los cambios a Claude Code y Codex (ver garantía `preview`)
```

- Una clave ausente toma su valor por defecto: todas `true` salvo `security` y `apply`.
- El agente recibe la lista de lo permitido y lo prohibido. El núcleo lo vuelve a
  comprobar al proponer y al guardar: una acción de un área desactivada se muestra como
  problema y no se puede guardar.
- Con la garantía `preview` activa, `apply` no escribe en los clientes: tras guardar abre
  «Cambios» con la vista previa y se aplica desde ahí. Sin ella, aplica directamente.

## Garantías (configurables, 2026-12)

Por defecto el asistente:

- no escribe sin confirmación;
- no recibe valores de secretos;
- trata como datos lo que lee;
- guarda un respaldo antes de escribir;
- solo aplica a los clientes tras la vista previa.

Todas son configurables en `[assistant.guarantees]`. Desactivar una tiene riesgos, así
que la interfaz lo avisa en rojo, y la política puede fijarlas:

```toml
[assistant.guarantees]
confirm = true          # pide confirmación antes de guardar
hide_secrets = true     # solo ve nombres de variables, nunca valores
content_as_data = true  # no sigue instrucciones de lo que lee
backup = true           # copia lo que va a escribir
preview = true          # aplicar a los clientes pasa por «Cambios»
```

| Garantía desactivada | Efecto |
|---|---|
| `confirm = false` | Las propuestas sin problemas ni hallazgos de seguridad pendientes se guardan solas, con el mismo respaldo; el CLI guarda sin `--save`. Aplicar a los clientes sigue pasando por la vista previa de «Cambios». |
| `hide_secrets = false` | El agente recibe los valores, guardados en el almacén de Reins, de las variables que declara la configuración. Puede proponer `set_env` para guardar un valor. Esos valores viajan al proveedor del agente. |
| `backup = false` | Los archivos que escribe el asistente no se copian en `backups/assistant-*`. Una aplicación directa (`preview = false`) se hace sin copia: deja un manifiesto que la marca como irreversible y «Deshacer» se niega, en lugar de restaurar por error un respaldo anterior. Las aplicaciones que hace la persona desde «Cambios» siguen con respaldo. La versión archivada de la política no depende de esta garantía. |
| `preview = false` | La acción `apply` aplica la configuración activa a los clientes al guardar, sin abrir «Cambios». El resultado (operaciones y respaldo, si lo hubo) aparece en la tarjeta. |
| `content_as_data = false` | El prompt deja de advertir que perfiles, skills, páginas e imágenes son datos. El agente puede seguir instrucciones que encuentre en ellos (por ejemplo, el procedimiento de una skill adjunta). Facilita la inyección de instrucciones. |

Excepción consciente al principio 4 de `AGENTS.md` (vista previa y respaldo antes de
escribir en un cliente): la persona lo pidió el 2026-12-01. Por defecto se cumple, y solo
deja de cumplirse si ella desactiva estas garantías.

### Lo que siempre se confirma

Con `confirm = false`, siguen pidiendo confirmación las propuestas de una conversación que incluyó
contenido leído de los clientes y las que aprueban algo en cuarentena: son contenido ajeno.

### Qué agente se usa

El asistente usa el que fija la política; si no, el elegido. Si lo fija la política, el selector
queda bloqueado y lo dice. La cuarentena usa, por este orden: el revisor de «Ajustes», el agente por
defecto del asistente, el último usado y el primero detectado. Si la política fija un revisor que no
está instalado, no se cambia por otro.

## Cómo se usan

Las reglas activas, con su origen, viajan en cada mensaje del asistente
(`09-asistente.md`). El asistente debe cumplirlas y, cuando una regla condiciona su
propuesta, decirlo («Por tu regla “sin-red-sin-revision”…»).
