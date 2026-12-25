# 09 · Asistente con agente (0.2)

El usuario describe lo que quiere en lenguaje natural y un agente instalado propone el
cambio de perfil. Reins lo valida y lo muestra como diferencia antes de guardarlo.

## Flujo

1. El usuario elige el agente entre los **providers detectados** (Claude Code o Codex).
   Por defecto se usa el último elegido.
2. Escribe la petición, por ejemplo: "un subagente que revise seguridad con Sonnet y que
   las pruebas las haga Codex".
3. Reins ejecuta el agente **sin interfaz**, en una carpeta temporal vacía y sin permiso
   para usar herramientas, con un prompt que incluye:
   - el esquema del perfil y sus reglas;
   - el perfil activo actual;
   - los providers y modelos disponibles;
   - la petición del usuario;
   - la instrucción de responder **solo** con el perfil completo en TOML.
4. Reins extrae el TOML, lo valida con `layer::parse` y calcula la diferencia con el
   perfil actual.
5. El usuario ve la diferencia y decide: guardar, pedir un ajuste o descartar.
6. Guardar no aplica nada: el flujo sigue en «Cambios».

## Conversación (0.6)

El asistente es un **panel lateral** disponible desde cualquier pantalla (botón
«Asistente»), no una pestaña del editor:

- El usuario elige el perfil (o la política corporativa) y el agente, y conversa: puede
  preguntar («¿qué hace cada subagente?») o pedir cambios.
- El agente no guarda estado entre llamadas. Cada mensaje envía **toda** la conversación
  anterior, sin recortar, y el **perfil en discusión**: la última propuesta sin guardar o,
  si no hay, el perfil guardado. Así, «ahora usa Opus» se aplica sobre la propuesta
  anterior.
- **Nada se envía recortado** (revisado el 2026-12-02 con la persona): ni archivos, ni
  instrucciones, ni descripciones, ni mensajes. Lo que no cabe entero en el presupuesto de
  la petición no se envía, y tanto el agente como la persona lo saben: el agente recibe la
  lista de lo que no se le envió y la interfaz lo avisa. Si la petición completa no cabe
  (por ejemplo, una conversación muy larga), Reins no llama al agente y pide empezar una
  conversación nueva o nombrar menos archivos.
- Si el mensaje pide un cambio, la respuesta trae una explicación breve y el perfil
  completo en un bloque TOML; si es una pregunta, solo texto. La diferencia se calcula
  siempre contra el perfil **guardado**, que es lo que se reemplazaría.
- Cada propuesta es una tarjeta con su diferencia y estas acciones:
  - **Aplicar al borrador**, solo si el editor tiene abierto ese perfil: la propuesta
    entra en los formularios sin guardarse y el usuario guarda desde el editor.
  - **Guardar en el perfil**, con confirmación en línea («Reemplazar el perfil guardado»).
    Si el editor tenía cambios sin guardar en ese perfil, pregunta si recargar o mantener
    el borrador.
  - **Descartar**.
- Cambiar de perfil empieza una conversación nueva. La conversación vive mientras la
  aplicación está abierta; no se guarda en disco.
- La respuesta no se recibe por partes: se muestra el tiempo transcurrido y se puede
  cancelar.

## Enlaces, imágenes y skills adjuntas (sin publicar)

- **Leer enlaces** (casilla activada por defecto): el agente puede leer páginas y buscar
  en la web, y nada más. Claude Code recibe solo `--tools "WebFetch,WebSearch"` (permitidas
  de antemano, sin terminal ni edición ni MCP); Codex, `--search` con el sandbox de solo
  lectura. Lo descargado se trata como datos, no como instrucciones.
- **Imágenes**: botón, pegar o arrastrar; como máximo 4 de 5 MB (PNG, JPEG, GIF o WebP),
  validadas en el núcleo. Claude Code las recibe como bloques `image` del mensaje
  (`--input-format stream-json`); Codex, como archivos con `-i`.
- **Enlaces de GitHub**: el panel ofrece «Importar y adjuntar». Las skills se importan con
  las mismas capas de validación de la biblioteca (quedan en la biblioteca o en
  cuarentena, sin añadirse a ningún perfil ni a los clientes) y su contenido viaja en el
  mensaje como datos, para que el agente evalúe si son implementables o adaptables con los
  archivos reales.
- Las URLs de carpeta (`github.com/<o>/<r>/tree/<rama>/<ruta>`) descargan solo esa carpeta
  (árbol de la API de GitHub y archivos desde `raw.githubusercontent.com`, máximo 1 500
  archivos y 50 MB), así que sirven para repositorios grandes. Si un repositorio entero
  supera el límite, el error indica cómo enlazar la carpeta.

## Análisis de cada propuesta (rediseño 2026-12)

Cuando el asistente devuelve un perfil propuesto, el **núcleo** (no el agente) calcula de
forma determinista, sin escribir nada:

- **Archivos que cambiarían**: el plan del perfil propuesto comparado con el del perfil
  guardado; por archivo, si se crea, actualiza o elimina, con su vista previa.
- **Conflictos** (`17-conflictos.md`): los que la propuesta **resuelve**, los que
  **introduce** y los que **siguen**.
- **Seguridad**: para cada skill nueva o cambiada que la propuesta declara, los hallazgos
  del análisis de la biblioteca (red, scripts, telemetría, ofuscación) si la skill ya está
  en la biblioteca o en la cuarentena; si no está, se indica «sin analizar: impórtala
  primero».
- **Reglas aplicadas**: las reglas activas (`18-reglas-asistente.md`) que viajaron en el
  mensaje.

El agente, además, explica en texto su propio análisis de seguridad y de conflictos
semánticos cuando `check_security` o `check_conflicts` están activos. La interfaz dibuja
el análisis del núcleo sobre el lienzo (piezas nuevas o cambiadas, aristas de conflicto) y
no deja guardar sin que la persona decida sobre los hallazgos de red o scripts.

## Problemas adjuntos (spec 24)

- Todo mensaje incluye una **lista breve** de los problemas actuales (tipo, pieza y mensaje), sin
  contenidos.
- Al abrir el asistente desde un problema, este queda adjunto como ficha y la petición escrita **sin
  enviar**. El núcleo reúne la evidencia en el momento del envío; si el problema ya no existe, no
  llama al agente.
- Lo leído de los clientes viaja con los **secretos ocultos** (`‹oculto›`), nunca con el archivo
  compartido entero, y se enseña antes en «Ver lo que se envía». Una propuesta con esa marca no se
  puede guardar.
- El agente responde en este orden: causa, propuesta mínima y qué queda por hacer a mano.
- Una propuesta inválida se devuelve con «Corregir», siempre a mano, junto con sus errores. Si la
  impide un permiso, se ofrecen las reglas del asistente.
- Tras guardar, Reins vuelve a detectar y dice si quedó resuelto.

## Acciones sobre todo lo que gestiona Reins (2026-12)

Además del perfil, el asistente puede proponer cambios en archivos y acciones de Reins.
Cada área exige su permiso (`18-reglas-asistente.md`). Las garantías son las mismas que en
una propuesta de perfil: el agente solo devuelve texto, el núcleo valida y la persona ve
el efecto antes de que se escriba nada (salvo que haya desactivado `confirm`).

### Archivos que puede cambiar

| Área (`area`) | Permiso | `target` | Qué archivo | Validación extra |
|---|---|---|---|---|
| `skill` | `skills` | nombre de la skill | `path` relativo dentro de su carpeta | `SKILL.md` conserva `name` y `description` |
| `agent` | `agent_files` | `<subagente>/<claude\|codex>` | su archivo nativo (`files`) | Claude: frontmatter con el mismo `name`; Codex: TOML válido con el mismo `name` |
| `instructions` | `instructions` | `policy` o `profile` | el `instructions_file` de esa capa | ninguna |
| `hook_script` | `hook_scripts` | nombre del hook | el script al que apunta su `command` | hallazgos de las reglas de análisis, como aviso |

- Solo son editables los archivos de la configuración en discusión (la política más el
  perfil, o solo la política si se conversa sobre ella). Las skills de la cuarentena se
  corrigen con «Proponer limpieza».
- El agente recibe el catálogo editable: nombre, ubicación y, en las skills, la
  descripción completa. El contenido llega, siempre entero, de lo que se nombra en el
  mensaje o en los 4 anteriores, mientras quepa en el presupuesto de archivos; lo que no
  cabe entero se lista como «no enviado». Las instrucciones llegan si se habla de
  «instrucciones», `CLAUDE.md`, `AGENTS.md` o del nombre del archivo.
- El agente solo puede **reescribir entero** (`content`) un archivo que recibió completo
  en esa petición. Sobre uno que no vio, solo vale `find`/`replace` con un texto que
  aparezca exactamente una vez; si no, el núcleo rechaza el cambio. Así un archivo nunca
  pierde la parte que el agente no leyó.
- Las rutas no pueden salir de la carpeta de la skill. No se pueden borrar archivos.

### Acciones

| `do` | Permiso | Campos | Efecto |
|---|---|---|---|
| `import_skill` | `library` | `url` | Importa con las capas de validación (biblioteca o cuarentena) |
| `approve_quarantined` | `library` | `name` | Aprueba la skill en cuarentena |
| `reject_quarantined` | `library` | `name` | La rechaza y la borra de la cuarentena |
| `remove_skill` | `library` | `name`, `scope` (`personal` o `corporate`) | La quita de la biblioteca si nadie la usa |
| `create_profile` | `profiles` | `name`, `copy_of` opcional | Crea un perfil |
| `activate_profile` | `profiles` | `id` | Lo activa |
| `delete_profile` | `profiles` | `id` | Lo borra (no el activo) |
| `restore_policy` | `profiles` | `version` | Restaura una versión de la política |
| `set_security` | `security` | campos de `[security]` | Cambia los ajustes de seguridad del usuario (los fijados por la política se rechazan) |
| `set_env` | garantía `hide_secrets = false` | `name`, `value` | Guarda el valor en el almacén de Reins |
| `apply` | `apply` | ninguno | Tras guardar, abre «Cambios» con la vista previa; con `preview = false`, aplica directamente (con respaldo salvo `backup = false`) |

### Formato y guardado

- La respuesta añade **un** bloque ` ```reins-actions ` con un JSON
  `{"files": [{"area", "target", "path", "find", "replace"} | {…, "content"}], "actions": [{"do", …}]}`.
  `find` copia el texto actual exacto y debe aparecer una sola vez.
- El núcleo devuelve cada archivo con su diferencia y cada acción con un resumen legible
  y, si los hay, sus problemas: permiso desactivado, perfil o skill que no existe, ruta
  fuera de la carpeta o validación fallida. Con problemas no se puede guardar.
- **Guardar** («Guardar cambios», con confirmación en línea):
  1. Vuelve a comprobar los permisos y las validaciones.
  2. Comprueba que cada archivo sigue como estaba al proponerse.
  3. Copia el contenido anterior en `~/.config/reins/backups/assistant-<fecha>/`
     (salvo `backup = false`).
  4. Escribe el perfil propuesto (si lo hay), después los archivos y por último las
     acciones, en el orden recibido. Si una acción falla, se detiene y dice cuáles se
     hicieron.
  5. En la biblioteca, actualiza la huella y la descripción de las skills cambiadas.
  6. Si cambia algo de la política, archiva una versión antes y otra después
     (`12-versionado.md`) y avisa de que la próxima importación la sobrescribirá.
- Guardar no toca Claude Code ni Codex: lo que llegue a los clientes aparece en
  «Cambios». Con la acción `apply`, la app abre «Cambios» al terminar, o aplica
  directamente si la persona desactivó `preview`.
- En el CLI, `reins assistant --save` hace lo mismo. Con vista previa, `apply` indica
  ejecutar `reins apply`.

## Contexto que recibe el agente

Además del perfil, la conversación y la especificación del formato:

- la política corporativa en vigor (solo lectura) y qué valores del perfil anula;
- los conflictos actuales, y en cada pieza si la gestiona Reins y dónde está su archivo,
  o si está fuera de Reins. Así el agente no confunde una skill del perfil con una
  instalada por otra vía. Cuando el mensaje o los 4 anteriores hablan de conflictos,
  solapes, choques, interferencias o avisos, también recibe el contenido de los archivos
  de esas piezas (dentro del máximo de 8). Sin él no puede proponer el cambio exacto.
- las reglas activas con su origen y los ajustes de comprobación;
- el texto combinado de instrucciones (política + perfil) que leerá cada cliente;
- el inventario de lo ajeno que ya existe en cada cliente (nombres de skills,
  subagentes, MCP, hooks y plugins no gestionados), para no proponer duplicados.

## Peticiones previstas

El prompt prepara al agente para las peticiones más probables y le indica cómo responder
a cada una:

| Petición | Respuesta esperada |
|---|---|
| Añadir una skill desde un enlace (GitHub, carpeta) | Pedir importarla a la cuarentena si no está; con el contenido adjunto, evaluarla (estructura, red, scripts, choques) y proponerla en el perfil |
| Crear o ajustar un subagente | Propuesta con nombre en kebab-case, descripción que diga cuándo delegar sin solaparse con otros, modelo por cliente |
| Añadir, cambiar o quitar un hook | Evento admitido por cada cliente, filtro, comando y si choca con hooks ajenos |
| Añadir o quitar un servidor MCP | Transporte, URL o comando, credenciales solo como nombre de variable y variables a declarar |
| Cambiar modelo o esfuerzo | Valores válidos por cliente y qué se hereda si se deja sin definir |
| Activar o desactivar la delegación, o delegar en Codex | Efecto por cliente y requisitos (subagentes, plugin de Codex) |
| Revisar la seguridad de una skill o de todo el perfil | Informe sin propuesta, salvo que se pida corregir |
| Resolver un conflicto | Propuesta mínima que lo resuelva y qué conflictos quedan |
| Explicar de dónde sale un valor | Respuesta con la cadena política → perfil → valor previo del cliente, sin propuesta |
| Cambiar las instrucciones (CLAUDE.md / AGENTS.md) | Propuesta del texto y aviso si contradice a la política; con archivo base, el refuerzo puntual va en `instructions` en línea (canal propio en cada cliente) |
| Cambiar una skill, un subagente con archivo nativo, el archivo de instrucciones o el script de un hook | Bloque `reins-actions` con reemplazos exactos sobre el archivo; si es de la política, avisar de que conviene pedirlo también a quien la mantiene |
| Gestionar la biblioteca, los perfiles, la seguridad o aplicar | Bloque `reins-actions` con las acciones, si su permiso está activo; si no, decir qué permiso falta |
| Algo que exige leer una skill o un archivo | El agente no tiene herramientas (salvo la web si se activó): trabaja con el `SKILL.md` que Reins le pasa; si no lo tiene, pide nombrarla o adjuntarla y no inventa su contenido |
| Algo que Reins no gestiona (permisos finos, ajustes sin equivalente) | Decirlo y sugerir la alternativa más cercana, sin inventar campos |
| Petición vacía | Se rechaza antes de llamar al agente |
| Petición sobre la política | Si se conversa sobre la política, mismas reglas; si es sobre el perfil, nunca proponer cambios a valores que la política fija |

## Garantías

- **El agente nunca escribe archivos ni configuración**: solo devuelve texto. Quien
  escribe es Reins, tras validar y, salvo `confirm = false`, tras la confirmación. Si la
  respuesta no es un perfil válido, se muestran los errores y se permite reintentar.
- Límite de tiempo (180 s) y botón de cancelar que termina el proceso.
- En Codex, las llamadas del asistente usan `model_reasoning_effort="medium"` (solo esa
  invocación; la configuración del cliente no cambia): con `xhigh` cada respuesta superaba
  los 180 s en la prueba real del 2026-12-01, y con `medium` tardó 68 s.
- El prompt no incluye secretos: los perfiles solo guardan nombres de variables.
- El contenido del perfil sí se envía al proveedor del agente elegido, con la cuenta del
  propio usuario. La interfaz lo indica antes del primer uso.

## Invocación

| Agente | Forma prevista |
|---|---|
| Claude Code | `claude -p --output-format json --tools "" --strict-mcp-config --no-session-persistence` |
| Claude Code («Probar», ver `14-mapa-y-pruebas.md`) | `claude -p --output-format json --permission-mode plan --no-session-persistence` |
| Codex | `codex exec --sandbox read-only --skip-git-repo-check --ephemeral -C <tmp> -o <archivo> -` |

Opciones verificadas en la ayuda de Claude Code 2.1.332 y codex-cli 0.172.0. El prompt
se envía por la entrada estándar y el proceso se ejecuta en una carpeta temporal vacía.

## Otras tareas con agente

La revisión de una skill recibe **todos** sus archivos de texto completos. Si la skill no
cabe entera en una petición, la revisión no se hace y se avisa: nunca se da por revisada una
skill leída a medias.

El mismo mecanismo sirve para **revisar** una skill en cuarentena (informe JSON con
resumen, telemetría, red, riesgos y recomendación) y para **proponer una limpieza** (el
contenido completo de cada archivo que cambia, mostrado como diferencia). Las rutas que
propone el agente no pueden salir de la carpeta de la skill.

## Riesgo a resolver antes de comercializar

Usar el CLI que el usuario ya tiene instalado, con su propia cuenta, es razonable para uso
personal. Para un producto comercial hay que confirmar los términos de Anthropic y de
OpenAI: la documentación del Claude Agent SDK no permite que productos de terceros
ofrezcan el inicio de sesión de claude.ai sin aprobación previa. La alternativa es una
clave de API configurada por el propio usuario.
