# 19 · Perfiles modulares, catálogo y composición guiada

Pregunta que responde: ¿cómo se arma una configuración completa (orquestador, subagentes,
skills, MCP, hooks e instrucciones) eligiendo piezas de un catálogo, conectándolas en el
lienzo con ayuda del asistente, y alternando entre varios perfiles personales y
corporativos, sin depender de carpetas externas?

**Estado**: implementado (2026-12-02). Las decisiones de interacción siguen la propuesta
`docs/design/proposals/composicion-lienzo.md` (ver «Decisiones de la implementación»). Sustituye partes de
`07-perfiles.md` (una sola política, `path` externo) y amplía `09-asistente.md`,
`16-lienzo.md`, `17-conflictos.md` y `18-reglas-asistente.md`.

## Objetivos

Lo que pidió la persona usuaria el 2026-12-01:

1. Varios perfiles **corporativos** y varios **personales**, con uno activo de cada tipo.
2. Todo **modular**, como las skills: subagentes, MCP, hooks e instrucciones viven en un
   catálogo y cada perfil elige qué usa.
3. **Sin interruptores en los clientes**: activar, desactivar, añadir o quitar una pieza
   se traduce en añadir o quitar sus entradas en los archivos de Claude Code y Codex.
4. **Todo sale de la carpeta de Reins**: lo que llega a los clientes está en
   `~/.config/reins`. Lo que hoy vive fuera (por ejemplo `~/skills-propias`) se copia una
   vez y Reins pasa a ser la fuente; la carpeta original queda intacta y desconectada.
5. **Composición en el lienzo**: se arrastran piezas a un perfil o a un subagente, se
   conectan y se ordena la delegación. Al conectar, el asistente pregunta qué se busca,
   y con la respuesta, las reglas, las buenas prácticas y las comprobaciones de solape
   propone la configuración: instrucciones y archivo nativo del subagente, `AGENTS.md` del
   orquestador y herramientas permitidas.
6. **Estructuras de delegación y de respuesta** explícitas: quién delega en quién, qué
   recibe cada subagente y qué devuelve.

## Conceptos

| Concepto | Qué es |
|---|---|
| **Pieza** | Una skill, un subagente, un servidor MCP, un hook (con sus scripts) o un bloque de instrucciones, guardados en formato de Reins |
| **Catálogo** | Almacén de piezas. No se activa: solo guarda. Hay uno personal y uno por cada perfil corporativo |
| **Perfil corporativo** | Lo obligatorio: las reglas y piezas que no se pueden saltar en un trabajo o una empresa. Se crea en Reins o se importa como `.reins`, y cada uno tiene su historial de versiones |
| **Perfil personal** | Una configuración de trabajo o un experimento («Orquestador Opus», «Prueba subagente seguridad») |
| **Composición** | Lo que declara un perfil: qué piezas usa, cómo se conectan, quién delega en quién y con qué modelo |
| **Contrato** | Lo que recibe un subagente al delegarle y lo que devuelve |
| **Configuración efectiva** | El corporativo activo más el personal activo. El corporativo gana y bloquea, como hoy (`03-capas-precedencia.md`) |

## Activación

| | Cuántos | Activos | Origen |
|---|---|---|---|
| Corporativos | Varios | Uno o ninguno; sin ninguno, solo rige el personal | Creado en Reins o importado (`.reins`) |
| Personales | Varios | Uno o ninguno | Creado en Reins o importado |

- Las dos elecciones son **independientes**: cualquier personal combina con cualquier
  corporativo. Si una combinación choca, el análisis lo dice antes de aplicar.
- `settings.toml` guarda `active_profile` y `active_corporate`.
- Activar no escribe en los clientes; el flujo sigue siendo plan, revisión y aplicación
  (con las garantías de `18-reglas-asistente.md`).
- Al aplicar otra combinación, Reins quita de los clientes lo que creó y ya no está en la
  configuración efectiva, y añade lo nuevo. Lo que no creó Reins no se toca (`state.json`).

## Almacenamiento

```text
$REINS_HOME/
  settings.toml                     active_profile, active_corporate, ajustes
  catalog/                          catálogo personal
    skills/<nombre>/                SKILL.md y archivos
    agents/<nombre>/agent.toml      subagente en formato de Reins (ver «Piezas»)
    agents/<nombre>/claude.md       archivo nativo literal, si se adoptó así (opcional)
    agents/<nombre>/codex.toml      ídem (opcional)
    mcp/<nombre>.toml               servidor MCP
    hooks/<nombre>/hook.toml        hook y, junto a él, sus scripts
    instructions/<nombre>.md        bloque de instrucciones
  corporate/<id>/
    policy.toml                     composición corporativa
    catalog/                        piezas propias de ese corporativo (misma estructura)
    history/<versión>/              versiones archivadas (12-versionado.md)
  profiles/<id>/profile.toml        composición personal
  library/quarantine/               cuarentena de importaciones (sin cambios)
  state.json, backups/              sin cambios
```

- Un corporativo solo usa piezas de **su** catálogo. Así su paquete `.reins` es
  autocontenido y su historial guarda el estado exacto. Al añadirle una pieza del catálogo
  personal, Reins la copia a `corporate/<id>/catalog/`.
- Un personal usa piezas del catálogo personal y puede **referenciar** las del corporativo
  activo (por ejemplo, delegar en un subagente corporativo). Si ese corporativo deja de
  estar activo, la referencia se marca como rota y no se instala.
- Ninguna pieza apunta fuera de `$REINS_HOME`: el campo `path` deja de existir en el
  esquema 2. Los scripts de los hooks y los archivos de instrucciones también se copian.

## Piezas

Cada tipo tiene un archivo TOML con los mismos campos que hoy tiene su entrada en el
perfil (`02-perfil-harness.md`), sin `name` duplicado, que sale del nombre del archivo o de
la carpeta.

- **Skill**: carpeta con `SKILL.md`, sin cambios.
- **Subagente** (`agent.toml`):

  ```toml
  description = "Revisa diffs antes de un commit."
  instructions = "…"                 # cuerpo; se ignora si hay archivo nativo literal
  [models.claude]
  model = "sonnet"
  [contract]                         # ver «Contratos»
  receives = ["objective", "scope", "acceptance", "restrictions", "required_evidence"]
  returns = { format = "markdown", statuses = ["completed", "blocked", "needs_input"], sections = ["Resultado", "Evidencia", "Límites"] }
  ```

- **MCP** (`<nombre>.toml`): transporte, URL o comando, `header_env`, `env_vars` y
  `extra` por cliente. Las credenciales, solo como nombre de variable.
- **Hook** (`hook.toml`): `event`, `matcher`, `timeout` y `command`. En el comando,
  `{dir}` se sustituye por la carpeta del hook, para que sus scripts viajen con él
  (`command = "{dir}/fmt.sh"`).
- **Instrucciones** (`<nombre>.md`): texto en Markdown.

## Composición (esquema 2)

```toml
schema = 2
providers = ["claude", "codex"]

[meta]
name = "Orquestador Opus"

[orchestrator]
instructions = ["contrato-base", "estilo-respuesta"]   # piezas, en este orden
skills = ["pdf", "pytest-skill"]     # disponibles para el orquestador (y, por herencia, para todos)
mcp = ["context7", "engram"]
hooks = ["fmt-on-save"]
delegates = ["ui-designer", "browser-tester", "security"]
[orchestrator.models.claude]
model = "opus"
[orchestrator.models.codex]
model = "gpt-6.1-sol"
effort = "xhigh"

[agents.ui-designer]                 # subagente usado en este perfil y sus conexiones
skills = ["ui-design"]               # precargadas en el subagente
mcp = ["stitch"]                     # solo para este subagente (ver «Exclusivo o compartido»)
delegates = []
providers = ["claude"]
[agents.ui-designer.models.claude]   # sustituye al modelo de la pieza en este perfil
model = "sonnet"

[agents.security]
from = "corporate"                   # pieza del corporativo activo
```

- `orchestrator.delegates` y `agents.<n>.delegates` forman el **grafo de delegación**.
- Un subagente que no aparece en `[agents]` no se instala, aunque esté en el catálogo.
- La sección `[assistant]` (`18-reglas-asistente.md`), `[security]`, `[[env]]` y
  `[delegation]` siguen igual.
- El esquema 1 se sigue leyendo solo para migrarlo (ver «Migración»).

### Exclusivo o compartido

- Una pieza en `[orchestrator]` está disponible para todos.
- Una pieza solo en `[agents.<n>]` es del subagente.

Al conectarla en el lienzo, el asistente pregunta y recomienda una opción
(`09-asistente.md`). Que la exclusividad se pueda imponer depende del cliente (ver la
tabla siguiente). Cuando no se puede, Reins lo dice en la propuesta y en el lienzo, y no
la presenta como garantizada.

## Traducción a los clientes

Verificado el 2026-12-01 en la documentación de Claude Code (`code.claude.com/docs/en/sub-agents`)
y en el código fuente de Codex (`codex-rs/core/src/agent/role.rs`,
`codex-rs/config/src/skills_config.rs`). Versiones instaladas: Claude Code 2.1.334 y
codex-cli 0.172.0. Se confirmará con esas versiones al implementar.

| Concepto | Claude Code | Codex |
|---|---|---|
| Instrucciones del orquestador | `~/.claude/CLAUDE.md` (enlace a la copia de Reins o bloque) | `~/.codex/AGENTS.md` |
| Skill disponible para todos | enlace en `~/.claude/skills/<n>` | enlace en `~/.agents/skills/<n>` |
| Skill de un subagente | se instala para todos y se precarga con `skills:` en el archivo del subagente. **No se puede ocultar** al resto: sigue invocable | se instala para todos. Los demás roles pueden **desactivarla** con `[[skills.config]] enabled = false` en su archivo de rol. Es la única forma de restringir, aunque deje entradas de desactivación |
| MCP para todos | `mcpServers` en `~/.claude.json` | `[mcp_servers]` en `~/.codex/config.toml` |
| MCP de un subagente | definición en `mcpServers:` del archivo del subagente: solo él lo conecta. **Exclusividad real** | **no admitido**: el archivo de rol no aplica `mcp_servers`. Opciones: instalarlo para todos e indicar en las instrucciones quién debe usarlo, o no instalarlo en Codex. El asistente pregunta |
| Hook para todos | `hooks` en `~/.claude/settings.json` | `~/.codex/hooks.json` |
| Hook de un subagente | `hooks:` en el archivo del subagente | no admitido: para todos o no se instala |
| Subagente | `~/.claude/agents/<n>.md` (frontmatter + cuerpo) | `~/.codex/agents/<n>.toml` (`developer_instructions`, modelo, esfuerzo) |
| Quién puede delegar en quién | `tools: Agent(a, b)` en el archivo de cada subagente; profundidad máxima: 3 niveles bajo la conversación principal | `[agents] max_depth` global; no se puede limitar en quién delega cada rol. Va en instrucciones |
| Herramientas del subagente | `tools` y `disallowedTools` (admite `mcp__<servidor>__*`) | solo desactivar funciones (`shell_tool`, `apps`, `plugins`…) en el rol |
| Desactivar una pieza | se quitan sus entradas y archivos | se quitan sus entradas y archivos (nunca `enabled = false`, salvo el caso de las skills de un subagente) |

## Contratos de delegación y respuesta

Cada subagente puede declarar `[contract]`:

- `receives`: campos que el orquestador debe darle al delegar. Por defecto, los del
  contrato de delegación de la persona usuaria: `objective`, `scope`, `known_context`,
  `acceptance`, `restrictions` y `required_evidence`.
- `returns`: formato, estados admitidos y secciones obligatorias.

Reins genera, de forma determinista y a partir del grafo y los contratos:

1. En el archivo de cada subagente, una sección «Contrato» con lo que recibe y lo que
   devuelve, y en quién puede delegar.
2. En las instrucciones del orquestador, un bloque «Delegación» con cada subagente, cuándo
   delegarle (su `description`), la plantilla del encargo y la respuesta que debe exigir.
   Si una cadena pasa por varios subagentes, el bloque la describe en orden.

El asistente redacta y ajusta el texto, pero la estructura sale del grafo. Los clientes no
obligan a un subagente a respetar el formato de respuesta. «Probar delegación»
(`14-mapa-y-pruebas.md`) se amplía: hace un encargo real y comprueba los estados y
secciones devueltos.

## Jerarquía

- **Delegación**: el grafo `delegates` (orquestador → subagentes → subagentes). En Claude
  Code se impone con `Agent(...)` hasta 3 niveles. En Codex se describe en las
  instrucciones y se ajusta `max_depth` a la profundidad del grafo.
- **Prioridad de instrucciones**: corporativo, después personal, después las propias del
  subagente. Dentro de cada capa, en el orden de `instructions`. El asistente se encarga de
  que no choquen, y el núcleo lo comprueba (ver «Comprobaciones»).

## Lienzo de composición

Amplía `16-lienzo.md`. El diseño se propone y revisa antes de implementarse.

- **Selector** de corporativo activo y de personal activo en la barra superior.
- **Panel de catálogo** con una pestaña por tipo, búsqueda y origen (personal o corporativo).
- **Arrastrar** una pieza al lienzo la añade al orquestador. Soltarla sobre un subagente
  la conecta a él.
- **Conectar** con los tiradores de los nodos:
  - MCP, skill o hook → subagente;
  - subagente → subagente (delegación);
  - instrucciones → orquestador.
- **Ordenar** las instrucciones y la lista de delegados arrastrando dentro del inspector.
- **Quitar o desconectar** es inmediato en el borrador. El asistente propone después cómo
  limpiar las instrucciones que la mencionaban.
- Todo cambio queda en un **borrador** del perfil hasta guardarlo. El lienzo marca lo
  nuevo, lo cambiado y lo que no se puede imponer en un cliente.

## El asistente en la composición

Cada conexión abre un diálogo breve en el panel del asistente:

1. **Pregunta el objetivo**: «¿Qué quieres que haga ui-designer con stitch?». Ofrece
   respuestas sugeridas y deja escribir libremente.
2. **Pregunta lo que decide la persona**, con una recomendación: exclusivo o compartido,
   y en Codex, qué hacer si no se puede imponer.
3. **Propone**, en un bloque `reins-actions` (`09-asistente.md`):
   - la composición (conexiones y modelos);
   - las instrucciones y el archivo nativo del subagente;
   - su contrato, sus herramientas permitidas y el bloque «Delegación» del orquestador.
4. **El núcleo comprueba** la propuesta y enseña la diferencia y los hallazgos. Se guarda
   según las garantías configuradas.

Sus permisos son los de `18-reglas-asistente.md`, más uno nuevo, `composition`: cambiar la
composición de un perfil, es decir, conexiones, delegación y orden. Está activo por defecto.

### Cuándo pregunta y cuándo no

La política corporativa se edita igual que un perfil personal: los mismos gestos, el mismo
diálogo y el mismo asistente. Lo que las distingue son las reglas: lo corporativo es
obligatorio (gana si choca) y solo se aplica mientras ese corporativo está activo.

| Gesto | Diálogo |
|---|---|
| Un **subagente**, se suelte donde se suelte | Siempre. Pregunta para qué se quiere y el asistente propone cuándo delegar en él, su contrato y el cambio en las instrucciones del orquestador **de la capa que se edita**; si esa capa no tiene instrucciones, crea un bloque nuevo en su catálogo y lo conecta |
| Skill, MCP, hook o instrucciones sobre un **subagente** | Siempre: objetivo, exclusivo o compartido y qué hacer en Codex |
| Skill, MCP, hook o instrucciones sobre el **agente principal** | No: se añade y el aviso ofrece «Pedir al asistente que ajuste las instrucciones». Una skill ya se activa por su descripción |
| Cualquier pieza que **ya está en la otra capa** | Siempre, para decidir qué hacer con el duplicado (ver abajo) |

El diálogo ofrece siempre «Conectar sin asistente».

### Piezas en las dos capas

Al conectar una pieza, el núcleo (`overlap`) comprueba si la otra capa ya la tiene:
editando la política, los perfiles personales; editando un perfil, la política del
corporativo activo. Lo que llega a los clientes depende del tipo:

| Caso | En los clientes | Qué ofrece el diálogo |
|---|---|---|
| Subagente, skill, MCP o hook con el **mismo nombre e idéntico** | Una sola copia, la corporativa. El duplicado solo está en Reins | Quitarlo del perfil personal (recomendado si nada depende de él) |
| Mismo nombre y **contenido distinto** | Una sola copia: gana la política y la personal se ignora mientras el corporativo esté activo | Quitarlo, o mantenerlo como versión para cuando no haya corporativo activo (recomendado) |
| **Instrucciones** con el mismo nombre o el mismo texto | **Se duplican**: las instrucciones de las dos capas se concatenan | Quitarlas del perfil personal (recomendado) |
| Subagente con **otro nombre y la misma descripción**, o MCP con otro nombre y el mismo destino (`url` o `command`) | **Se duplican**: los clientes ven dos piezas que hacen lo mismo | Avisa; la persona decide si quita la personal |
| Editando un perfil, la pieza ya está en la **política activa** | Una sola copia, la corporativa | Avisa de que no hace falta (idéntica) o de que no se usará mientras ese corporativo esté activo (distinta). Se puede añadir igual, como versión para cuando no lo esté |

El aviso enumera también:

- **Qué perfiles personales** la tienen; se elige de cuáles quitarla (por defecto, el activo).
- **Qué depende de ella** en esos perfiles: subagentes que delegan en ella y piezas
  conectadas solo a ella. Si hay dependencias, se recomienda mantenerla.
- **Qué pasa al desactivar el corporativo**: si se quitó del perfil, deja de instalarse.

Quitar del perfil personal (`overlap::remove_from_profile`) retira la referencia, nunca la
pieza del catálogo. Las delegaciones de otros subagentes personales hacia ella se
conservan porque el corporativo la sigue aportando; si después se desactiva ese
corporativo, la comprobación de delegación las marca como error en vez de borrarlas en
silencio. Con el asistente, la retirada se hace al guardar su propuesta; si se descarta,
no se quita nada.

## Comprobaciones deterministas

El asistente propone, pero cada propuesta pasa por el núcleo. Las que bloquean impiden
guardar.

| Comprobación | Nivel |
|---|---|
| Pieza referenciada que no existe en el catálogo correspondiente | bloquea |
| Ciclo en la delegación | bloquea |
| Profundidad mayor que la admitida por un cliente de destino | bloquea en ese cliente |
| Subagente en `[agents]` al que nadie delega | aviso |
| MCP o hook que no queda conectado a nadie | aviso |
| Exclusividad pedida que el cliente no puede imponer | aviso visible en la propuesta y en el lienzo |
| Solape de descripciones (`17-conflictos.md`), ahora también entre subagentes del mismo grafo | aviso |
| Instrucción del perfil que contradice una del corporativo (detección por reglas, más el análisis del asistente si `check_conflicts`) | aviso |
| Contrato que exige devolver una sección que el subagente no puede producir con sus herramientas (por ejemplo, evidencia de navegador sin MCP de navegador) | aviso |
| Pieza del corporativo usada por un personal cuando ese corporativo no está activo | bloquea su instalación |

## Migración desde la configuración actual

Automática, con respaldo y reversible, y antes **en una copia** (`--home`) para
comprobarla:

1. Copia completa de `$REINS_HOME` a `backups/migration-<fecha>/`.
2. Las skills con `path` se copian a `catalog/skills/` (con su huella).
   `library/skills/` pasa a `catalog/skills/`.
3. Los subagentes del perfil (y sus archivos nativos de `library/agents/`) pasan a
   `catalog/agents/<n>/`.
4. Los MCP y hooks en línea pasan a `catalog/mcp/` y `catalog/hooks/`. Si el comando de un
   hook apunta a un script existente (`~/bin/fmt.sh`), el script se copia a la carpeta del
   hook y el comando se reescribe con `{dir}`.
5. `instructions_file` y el texto `instructions` pasan a `catalog/instructions/` y a
   `orchestrator.instructions`.
6. La política actual pasa a `corporate/<id>/` con su historial. Sus skills, a su catálogo.
7. Cada perfil se reescribe en esquema 2. El anterior queda como `profile.v1.toml`.
8. `reins plan` debe mostrar solo cambios de destino de los enlaces (de `~/skills-propias/…`
   a `~/.config/reins/catalog/…`) y ningún cambio de contenido.
9. «Probar» con Claude Code y Codex antes y después debe dar el mismo resultado.

`~/skills-propias` no se modifica. Lo que lea de ahí (por ejemplo OpenCode) deja de recibir
los cambios hechos en Reins. Añadir OpenCode como cliente queda fuera de esta
especificación.

## Fases de implementación

Se implementan todas, en este orden, sin detenerse entre fases:

1. Catálogo, esquema 2 y migración (con la copia desde `~/skills-propias`).
2. Varios corporativos, cada uno con su catálogo e historial.
3. Composición: conexiones, exclusividad, delegación y su traducción a los clientes.
4. Contratos y bloque «Delegación».
5. Comprobaciones deterministas.
6. Lienzo de arrastrar y conectar, y diálogo del asistente al conectar.
7. «Probar delegación» con comprobación del formato de respuesta.

## Pruebas de aceptación

- Migración de la configuración real en una copia:
  - `reins plan` sin cambios de contenido;
  - «Probar» igual antes y después;
  - ningún enlace de los clientes apunta fuera de `$REINS_HOME`.
- Dos corporativos y dos personales: cambiar cada uno y aplicar instala y retira solo lo
  suyo. Lo ajeno sigue intacto.
- Desactivar una pieza la quita de los archivos de los clientes, sin `enabled = false`.
- MCP conectado a un subagente:
  - en Claude Code, aparece solo en su archivo, y «Probar» lo ve en ese subagente y no en
    el orquestador;
  - en Codex, la propuesta avisa de que no se puede imponer.
- Grafo con un ciclo y otro con 4 niveles: el núcleo los rechaza, y el segundo solo en
  Claude Code.
- Lienzo (WKWebView, claro y oscuro):
  - arrastrar una skill a un subagente;
  - conectar un MCP: el asistente pregunta el objetivo y la propuesta incluye el archivo
    del subagente, su contrato y el bloque «Delegación»;
  - guardar y aplicar con vista previa.
- El diálogo con Claude real produce una propuesta que pasa las comprobaciones.

## Riesgos y límites

- La exclusividad de skills no se puede imponer en Claude Code, y la de MCP y hooks no se
  puede imponer en Codex. Se muestra siempre como tal.
- Los contratos y la jerarquía en Codex son instrucciones, no restricciones.
- Mover la fuente a Reins separa `~/skills-propias` de Claude Code y Codex. Es lo decidido.
- El esquema 2 rompe la compatibilidad de los paquetes `.reins` antiguos: se importan
  migrándolos al vuelo.

## Decisiones de la implementación (2026-12-02)

La propuesta de diseño dejó cinco decisiones abiertas. La persona pidió implementar todas las
fases sin detenerse, así que se tomaron las recomendadas, que quedan pendientes de su revisión:

1. **Conectar**: se hace soltando piezas del catálogo sobre el agente principal o un
   subagente, o con el menú «Añadir a…» desde el teclado. Todavía no hay tiradores para unir
   nodos que ya están en el lienzo.
2. **Catálogo y paneles**: el catálogo convive con el panel del asistente y con el inspector.
3. **Agente principal**: soltar una skill, un MCP, un hook o instrucciones en él no abre el
   diálogo; se añade directamente y un aviso lo confirma. Revisado el 2026-12-02 con la
   persona: un subagente y cualquier pieza duplicada en la otra capa sí lo abren (ver
   «Cuándo pregunta y cuándo no»).
4. **Sin borrador**: la propuesta del asistente se guarda como cualquier otra (confirmación,
   respaldo), y «Conectar sin asistente» guarda directamente en el perfil, sin borrador
   intermedio. Deshacer pasa por el respaldo y el historial.
5. **«Copiar a mi catálogo»** para referencias corporativas rotas: no está implementado; la
   referencia rota se avisa en la validación.

Otros datos de la implementación:

- El catálogo personal vive en `catalog/` y la biblioteca anterior (`library/skills`) se
  migró a él. La cuarentena y el índice siguen en `library/`.
- Una política solo se resuelve con el catálogo de su corporativo, para que viaje completa
  al exportarla. Soltar en ella una pieza del catálogo personal la **copia** al catálogo
  corporativo (si no tiene ya una con ese nombre) y la referencia queda como propia. Un
  cambio en el lienzo que dejaría una referencia sin resolver se rechaza en vez de guardarse.
- `corporate_dir()` es la carpeta del corporativo **activo**, y el historial, los paquetes y
  las posiciones del lienzo trabajan sobre ella. Guardar una política sin corporativo activo
  crea uno con el nombre de la política.
- Un paquete `.reins` de composición lleva el texto y solo las piezas de su catálogo que usa.
  Uno de política se importa al corporativo de su nombre, que queda activo si no había
  ninguno o si era el mismo.
