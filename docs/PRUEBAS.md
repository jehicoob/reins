# Pruebas

## Automáticas

| Comando | Qué cubre |
|---|---|
| `cargo test --workspace` | 650 pruebas en macOS: 444 unitarias del núcleo, 2 del CLI, 139 de integración (`core/tests/`) y 65 de la app (36 de los comandos en `app/src-tauri/src/tests.rs`, 13 del comando de terminal en `cli.rs`, 8 del puente WSL en `wsl.rs` y 8 con un `wsl.exe` falso en `wsl_tests.rs`). Algunas solo existen en Unix o en Windows |
| `cargo llvm-cov --workspace --fail-under-lines 95` | Cobertura de líneas de todo el Rust (núcleo, CLI y comandos de la app); mínimo obligatorio del 95 %. El 2026-12-02: 98,76 % según llvm-cov (que incluye los módulos de prueba) y 99,25 % contando solo código de producción; tras la vista de pieza, 98,70 % (`core/src/piece.rs`: 98,95 %); el 2026-12-03, con el despachador, 98,48 % (`core/src/rpc.rs`: 97,57 %); con la distribución, 98,39 % y, con Windows y WSL integrados, 98,26 %; con la importación segura (spec 23, 2026-12-25), 98,2 %; con la resolución de problemas (spec 24, 2026-12-25), 97,85 %; con el idioma (spec 25), 96,75 % (`app/src-tauri/src/cli.rs`: 93,53 %: la instalación de verdad desde los comandos necesita el CLI junto al ejecutable y se prueba en `cli::tests` con una app falsa; la parte de Windows no se compila en macOS) |
| `cargo clippy --workspace --all-targets -- -D warnings` | Calidad del código Rust, incluidos `unwrap`/`expect` fuera de pruebas y documentación obligatoria |
| `cargo fmt --check` | Formato |
| `cd app && pnpm typecheck && pnpm build` | Tipos y compilación de la interfaz |
| `python3 -m unittest discover -s scripts/tests` | 18 pruebas de `scripts/release.py` (spec 22): versiones y etiqueta, clave pública pendiente, nombres estables por plataforma, firmas obligatorias, CLI dentro del `.app`, notas desde el `CHANGELOG.md`, `latest.json`, `SHA256SUMS.txt` y nunca sobrescribir |
| `cd app && pnpm tauri build --bundles app` | La app se empaqueta en local sin claves ni CLI previo (el CLI y los artefactos del actualizador solo se añaden en la release; ver `docs/DISTRIBUCION.md`) |

Todas usan directorios personales temporales y un `PATH` de búsqueda propio: nunca tocan la
configuración real ni lanzan los `claude` o `codex` reales. Las que necesitan un agente usan
scripts falsos (`Paths.search_path` en el núcleo, `PATH` del proceso hijo en el CLI, `tauri::test`
en la app).

Lo que queda sin cubrir es, sobre todo, la descarga real por red (importar desde una URL o
GitHub), el cuerpo de `main()` de la app (abre la ventana) y ramas defensivas inalcanzables
(errores de serialización, `slugify` vacío).

- **`core/tests/cli_flow.rs`** (19): el binario `reins` con `--home` temporal: todos los
  subcomandos en texto y `--json`, confirmaciones, errores y estado en disco.
- **`core/tests/problems_flow.rs`** (32): resolución de problemas (spec 24): acciones de cada tipo,
  archivos cambiados fuera y ajenos, secretos ocultos, confirmación obligatoria, comprobación
  posterior, revisor y CLI.
- **`core/tests/lib_flow.rs`** (17): la fachada del núcleo con agentes falsos: asistente,
  análisis, composición, conflictos, adopción, verificación y variables.
- **`core/tests/overlap_more.rs`** (3): piezas en las dos capas en ambas direcciones y
  retirada del duplicado.
- **`core/tests/piece_flow.rs`** (5): vista de pieza (spec 20): leer cada tipo de pieza
  desde un perfil o la política (archivos, uso, otros perfiles, archivo recibido tal cual,
  sustitución de modelo), guardar con validación, «Cambió mientras editabas» y
  «Guardar encima», respaldo en `backups/piece-*`, índice de la biblioteca y versión de la
  política; piezas corporativas de solo lectura en un perfil; `set_providers` y `set_model`
  (negado con archivo nativo).
- **`core/tests/rpc_flow.rs`** (3): `reins rpc` (spec 21) con `--home` temporal: petición
  correcta con las mismas claves que la interfaz, errores en JSON (comando desconocido, de
  la ventana, argumento que falta), petición ilegible con código 2 y cancelación de un
  agente falso lento al cerrar la entrada estándar.
- **`app/src-tauri/src/cli.rs`** (13): comando de terminal (spec 22) en un directorio personal
  temporal con una app falsa: enlace `~/.local/bin/reins` creado, idempotente y quitado; aviso
  si la carpeta no está en el `PATH`; nunca se sustituye ni se quita un `reins` ajeno (archivo
  o enlace a otro binario) y sí un enlace roto; negativa sin el binario incluido; copia estable
  de un AppImage que se renueva cuando cambia la app. En Windows, funciones puras: añadir la
  carpeta una sola vez al `PATH` del usuario (sin distinguir mayúsculas, comillas ni barra
  final), quitar todas sus apariciones conservando las `%VARIABLES%`, estado a partir del
  `PATH` y scripts de PowerShell que nunca interpolan el valor.
- **`app/src-tauri/src/tests.rs`** (35): cada comando por IPC con `tauri::test`, la lista de
  comandos frente a `app/src/api.ts` (y frente al despachador del núcleo más los comandos de
  la ventana), la validación de argumentos (también los desconocidos y el cuerpo que no es
  JSON), las escrituras simultáneas al catálogo serializadas y los comandos de la vista de
  pieza (`read_piece`, `piece_fields`, `patch_piece_text`, `set_piece_body`,
  `save_piece`); `cli_status`, `install_cli` y `uninstall_cli` sin el CLI junto al ejecutable
  de pruebas (estado, negativa sin tocar nada y quitar sin nada instalado).

- **`core/tests/flow.rs`** (13): esfuerzo de Claude en `effortLevel` y archivos base
  combinados (política primero); delegación desactivada con `Agent` en
  `permissions.deny` conservando reglas ajenas; aplicación completa e idempotencia, conservación de
  contenido ajeno, restauración de valores anteriores, negativa ante elementos ajenos,
  deriva, eliminación, reversión, instrucciones enlazadas, precedencia corporativa,
  delegación y skills inválidas.
- **`core/tests/library_flow.rs`** (10): skill limpia instalada, añadida al perfil y
  enlazada; cuarentena y aprobación; skill en cuarentena que bloquea la aplicación;
  recomendación del agente que manda a cuarentena; limpieza aceptada y vuelta a analizar;
  importación de ZIP y rechazo de *zip slip*; plugin con skills, subagentes y MCP; ida y
  vuelta de un paquete de perfil y detección de alteraciones; política que fija la
  seguridad; capas heredadas y migración.
- **`core/tests/adopt_flow.rs`** (5): descubrimiento y clasificación sobre una instalación
  realista, con descripciones en varias líneas; adopción que toma el control sin reescribir (plan sin cambios y archivos
  idénticos); variables que faltan sin exponer valores; hooks propios que conviven con los
  ajenos, se reemplazan en su sitio y se retiran; instrucciones por archivo con canales
  adicionales.
- **`core/tests/history_flow.rs`** (3): guardados archivados y sin duplicados, con el
  estado previo de una política sin historial; comparación de texto y skills, exportación
  y restauración exacta de una versión antigua; importación de una versión más antigua
  rechazada sin confirmación y aceptada con ella.
- **Unitarias**: reglas de `scan` (scripts, red, dominios, telemetría, credenciales,
  ofuscación, ejecutables, niveles), extracción de JSON y TOML de respuestas de agentes,
  ejecución de un agente falso con límite de tiempo, conversión de MCP de plugins sin
  secretos, URLs de GitHub, rutas seguras, ajustes bloqueados, perfiles y diferencias;
  lector de frontmatter (varias líneas, bloques, listas, comillas), conversión de
  subagentes nativos sin pérdida y rechazo de estructuras anidadas, modelos sugeridos,
  árbol y vista previa del explorador sin salir de la raíz; script de un comando de hook;
  comparación de «Probar» (verificado, no cargado, ajeno, manual) y respuesta sin JSON;
  respuesta del chat separada en texto y TOML; comillas de la terminal; resumen legible de
  cambios entre perfiles; herencia de modelo y esfuerzo (incluido el valor previo a Reins);
  lectura de eventos de delegación de Claude Code y Codex; sesiones guardadas; edición de
  cabeceras de la vista de pieza (YAML por líneas con su línea de error, comillas cuando
  hacen falta, listas en bloque y en línea, cuerpo de ida y vuelta, TOML con comentarios) y
  escritura de todo o nada; despachador `rpc` (cada comando implementado, comandos de la
  ventana rechazados, argumentos validados por clave, `serve` con una respuesta por línea,
  petición ilegible y vigilancia de la entrada estándar).

## Verificación con servicios reales (2026-11-29)

- **GitHub**: `reins library add https://github.com/anthropics/skills/tree/main/skills/pdf`
  descargó y analizó la skill; quedó en cuarentena por sus scripts (nivel estándar), se
  aprobó, se exportó en un `.reins` y se importó en otro directorio, donde volvió a quedar
  en cuarentena.
- **Claude Code 2.1.332**: `reins library review` devolvió en 13 s un informe en español
  con riesgos y recomendación.
- **Codex 0.172.0**: `reins assistant --agent codex` devolvió en 28 s un perfil completo
  válido con el subagente pedido.

- **«Probar» con la configuración real (0.6)**: `reins verify --agent claude` (15 s)
  y `--agent codex` (42 s) verificaron los 3 subagentes y la mayoría de skills; marcaron
  como no cargados los MCP que de verdad no conectan y las skills de la política aún sin
  aplicar, y reconocieron las skills de invocación manual.
- **Chat con Claude Code real (0.6)**: una pregunta (2 s) y un cambio que dependía del
  mensaje anterior (36 s) devolvieron una respuesta correcta y una propuesta válida.

- **Delegación real (sin publicar)**: `reins verify --delegation browser-tester` confirmó
  la delegación (7 s, 0,22 USD); `--delegation off` detectó que aún delegaba porque el
  cambio no estaba aplicado. `--settings '{"permissions":{"deny":["Agent"]}}'` quitó la
  herramienta `Agent` de la sesión (comprobado en el evento `init`).
- **Asistente con enlaces, imágenes y skills (sin publicar)**: importó
  `leonxlnx/taste-skill` a cuarentena y tres skills de `nexu-io/open-design` por carpeta (el
  repositorio entero, de 3,6 GB, dio el error que indica enlazar la carpeta); con lectura
  web y esas skills adjuntas, Claude Code leyó los README y evaluó las cuatro contra el
  perfil en 54 s. Una captura adjunta fue descrita correctamente por Claude Code (4 s) y por
  Codex con `--search` (8 s).
- **Conversación única (sin publicar)**: el chat abrió la conversación con `--session-id`
  en una carpeta con espacios y su transcripción quedó donde Reins la busca; la siguiente
  apertura usa `--resume`.
- **Chat de sesión real (sin publicar)**: proceso `stream-json` con Haiku en una carpeta
  temporal: dos mensajes en la misma sesión, una orden denegada sin efecto y, tras
  reanudar con `--resume` y la regla permitida, la orden ejecutada; 15 eventos guardados.

- **Adopción sobre una copia de la configuración real** (con un `.env` ficticio): 173
  destinos adoptados, plan con 0 cambios y 0 conflictos; el único aviso fue una variable que
  de verdad falta (`CLOUDFLARE_API_TOKEN`, que usa el MCP `cloudflare`).

### Asistente que investiga y analiza (2026-12-01)

Matriz de 12 peticiones con `reins assistant` sobre la configuración real (80 skills, 3
subagentes, 6 MCP, política corporativa), sin `--save`:

| Petición | Agente | Resultado |
|---|---|---|
| Skill desde un enlace de GitHub (`--web`) | Claude | Sin propuesta: pide importarla y avisa de que ya existe una skill `pdf` (choque de nombre) |
| Subagente de seguridad de PR sin solaparse | Claude | Propuesta válida; análisis: 1 archivo nuevo; avisa de la contradicción con `AGENTS.md` |
| Hook de Prettier solo en Claude Code | Codex | Propuesta válida con `providers`; el núcleo detecta el choque con el hook ajeno `PostToolUse` |
| MCP oficial de GitHub con token | Claude | Propuesta válida con `bearer_env` y `[[env]]`; dominios y permisos del token en «Seguridad» |
| Modelo y esfuerzo de Codex | Codex | Propuesta válida; análisis: 2 cambios en `config.toml` (68 s) |
| Delegar revisiones visuales en `ui-designer` | Claude | Sin propuesta: explica que se instala desde archivos nativos y qué cambiar en ellos |
| Revisar la seguridad de las skills | Claude | Informe sin TOML con decisiones priorizadas |
| Resolver un solapamiento de skills | Claude | Sin propuesta: el perfil no tiene campo de descripción; propone el texto para cada `SKILL.md` |
| ¿De dónde sale el modelo de Claude Code? | Codex | Respuesta correcta: perfil personal, la política no lo fija |
| Instrucciones «responde en español» | Claude | Detecta que ya está cubierto en el archivo de instrucciones |
| Instalar Docker Desktop | Codex | Lo rechaza (fuera de alcance) y cita la preferencia por Colima de las instrucciones |
| Regla del asistente en la política (`@policy`) | Claude | Propuesta válida; análisis: regla con origen corporativo, 0 archivos de cliente |

Defectos encontrados y corregidos en la misma prueba:

- Una petición vacía llegaba al agente (gasto inútil): ahora se rechaza antes.
- El ejemplo del esquema que lee el agente no tenía hooks, `[[env]]`, `providers` en skills
  ni `extra`/`files` en subagentes, y dos respuestas lo negaron («no hay hooks», «no se
  pueden limitar herramientas»). Se completó y una prueba comprueba que el ejemplo es una
  capa válida; repetidas, ambas peticiones salieron bien.
- El agente intentaba leer archivos sin tener herramientas y llegó a inventar el contenido
  de una skill: el prompt lo prohíbe y pide adjuntarla; repetido, lo dijo sin inventar.
- Codex con el esfuerzo `xhigh` del usuario superaba los 180 s en cada respuesta: el
  asistente usa `medium` solo en esas llamadas (68 s).

**Acciones del asistente (2026-12-01, tarde)**: la fila «Resolver un solapamiento de
skills» acababa en «aplícalo tú». Con el bloque `reins-actions` se hicieron dos pruebas con
`reins assistant --agent claude --json`, sobre la configuración real y sin `--save`:

1. Cambiar la descripción de una skill de la política: se propone solo la `description`
   del `SKILL.md`, sin problemas, marcada como de la política y con el aviso de pedir el
   cambio a quien la mantiene.
2. Cambiar la descripción del subagente `security` en su archivo nativo, crear un perfil
   copiando el activo y aplicar. Se propone el cambio en los dos archivos nativos (Claude
   Code y Codex) y la acción de crear el perfil. No propone `apply` porque ese permiso
   está desactivado por defecto, y explica dónde activarlo.

El guardado lo cubren dos pruebas de integración: `assistant_file_changes_are_validated_backed_up_and_archived`
(skill, subagente y script de hook, con respaldo, comprobación de que el archivo no cambió
y versión de la política) y `assistant_permissions_are_enforced_and_actions_run_in_order`
(permiso retirado entre proponer y guardar, acciones en orden, `apply` y perfil
inexistente). En WKWebView (claro 1440, oscuro 960) se recorrieron:

- la tarjeta con un archivo y dos acciones, confirmación «Confirmar: 1 archivo(s) y
  2 acción(es)», nota de guardado y apertura de «Cambios» por `apply`;
- la hoja de reglas con sus nueve permisos y tres garantías, y el aviso en rojo al
  desactivar `confirm`.

Ningún error de JavaScript.

**Conflictos «fuera de Reins» que sí eran de Reins (2026-12-01, noche)**: a «aun veo que
quedan conflictos, que sucede?», el asistente contestó que `design-md`, `extract-design-md`,
`mysql-best-practices` y `postgres-best-practices` no eran de Reins y pidió adjuntarlas.
Están en el perfil (carpetas fuera de `~/.config/reins`). Tenía dos causas:

- el mensaje no las nombraba, así que no recibió sus `SKILL.md`;
- los conflictos llegaban sin dueño, y la skill ajena `synced` le hizo suponer otro origen.

Ahora cada pieza de un conflicto lleva «de Reins; archivo en …» o «fuera de Reins». Si se
habla de conflictos, también llega el contenido de esas piezas. Repetida la misma pregunta
con Claude (sin `--save`), reconoce que las cuatro son del usuario y propone reescribir la
descripción de `extract-design-md` y `mysql-best-practices`. Con esas descripciones, en una
copia temporal, `reins conflicts` da «Sin conflictos»; con las originales vuelven los dos
avisos.

`backup` y `preview` pasaron a ser garantías configurables. Lo comprueba la prueba
`assistant_apply_without_preview_or_backup_is_direct_and_irreversible`: aplica
directamente, no copia nada y «Deshacer» se niega en lugar de restaurar otro respaldo.

**Perfiles modulares (spec 19, 2026-12-02)**:

- **Migración en una copia de la configuración real**: `~/.config/reins`, los archivos de
  Claude Code y Codex y `state.json` con las rutas reescritas. Después,
  `reins --home <copia> migrate`, `plan` y `apply --yes`.
  - La política pasó a `corporate/<id>/` (activa) y el perfil a composición.
  - El plan dio 162 actualizaciones, todas de destino de enlaces (80 skills por cliente y el
    archivo de instrucciones de cada uno), y 0 errores.
  - Una huella del contenido efectivo de los clientes antes y después dio 0 diferencias:
    skills resueltas a su contenido, subagentes, `CLAUDE.md`/`AGENTS.md`, reglas, hooks,
    `settings.json`, `config.toml` y MCP de `~/.claude.json`.
  - Ningún enlace quedó fuera de `~/.config/reins`.
- **Pruebas de extremo a extremo** (`core/tests/compose_flow.rs`):
  - MCP, skill y hook exclusivos, cadena de delegación y contrato en cada cliente;
  - migración con carpetas externas;
  - cambio de corporativo que instala y retira solo lo suyo.
- **Claude real sobre la copia migrada**, sin guardar, con el mensaje del diálogo de
  conexión:
  - Propuso la composición con `codex = "skip"`, los cambios en el archivo nativo de
    `ui-designer`, el contrato en `agent.toml` y el ajuste del archivo de instrucciones.
  - El núcleo rechazó un contrato mal formado (`receives` como texto); el prompt se aclaró
    después.
  - El análisis señaló una deriva real en `~/.claude/agents/ui-designer.md`, modificado
    fuera de Reins, en vez de pisarlo.
- **WKWebView** (claro 1440 y oscuro 960, con datos de ejemplo):
  - la arista de delegación con punta;
  - el selector de corporativo con «Ninguno»;
  - el catálogo con sus pestañas y una pieza corporativa;
  - arrastrar `context7` sobre `ui-designer`, que resalta el destino y abre el diálogo con
    la recomendación;
  - «Conectar sin asistente» con la edición exacta y la arista de uso;
  - «Añadir a…» por teclado.

  Ningún error de JavaScript.

**Aplicar de verdad, con respaldo y reversión**: el asistente añadió con `--save` una skill
temporal (carpeta externa) al perfil real; `reins plan` mostró 2 enlaces nuevos;
`reins apply --yes` los creó (respaldo `1796111080660`); `reins verify --agent claude`
(15 s) la dio por **verificada** junto a 84 piezas más (y como no cargados los 4 MCP que
ese día no conectaban); `reins rollback` borró los enlaces y, tras restaurar el perfil
(mismo SHA-256 que antes), `reins plan` volvió a 0 cambios.

## Prueba visual de la interfaz

macOS no tiene WebDriver para Tauri, así que la interfaz se prueba en un navegador con un
sustituto del puente IPC:

```bash
cargo build -p reins-core
sh app/e2e/generate-fixtures.sh      # datos generados por el CLI real en un directorio temporal
sh app/e2e/generate-fixtures.sh en   # los mismos, en inglés (para ?lang=en)
cd app && pnpm exec vite             # http://localhost:5173/e2e/index.html
```

Los datos de perfiles, política, biblioteca, plan y ajustes los genera el CLI real. Las
respuestas de los agentes son **simuladas** en esta prueba; su invocación real se verificó
con el CLI (apartado anterior).

Recorrido verificado con `playwright-cli` (Lienzo, 2026-12-01), claro y oscuro, a 1440 y
860 px: lienzo inicial centrado con conflictos marcados; inspector de un subagente en
conflicto; «Resolver con el asistente» redacta la petición con el conflicto concreto y
mantiene la pieza a la vista; propuesta con P1…Pn, análisis (1 resuelve · 0 introduce · 1
sigue), encuadre automático de las piezas afectadas sin solapar grupos desplegados y
arista de conflicto que esquiva los nodos; guardar con confirmación en línea; panel
«Aplicar» con diff por archivo y rutas largas que se parten; menús de perfil y «⋯»; «Ir
a…» (⌘P); vista de lista con el árbol completo y vuelta al lienzo; hojas de Reglas del
asistente (interruptores, reglas de la política con candado), Ajustes, Biblioteca,
Variables, Historial, Adopción y Clientes y avisos; cajón de archivos con la pieza de cada
entrada; panel inferior al estrechar la ventana con la pieza inspeccionada a la vista.
Las respuestas del agente son simuladas en esta prueba; las reales están en el apartado
anterior.

**Motor real de la app (WebKit del sistema).** Tauri usa en macOS el WKWebView del sistema, no
Chromium. Un recorrido solo en Chromium no basta: la primera instalación del Lienzo
mostraba todas las hojas colapsadas a 99 px y el título con un anillo de foco, y ninguna de
las dos cosas aparecía en Chromium ni en el WebKit 26.5 de Playwright. `app/e2e/wkprobe.swift`
abre la misma página de prueba en el WKWebView del sistema, abre cada hoja, el inspector, el
panel de aplicar, el asistente y «Ir a…», mide su altura y guarda capturas con
`takeSnapshot` (no requiere permiso de grabación de pantalla):

```bash
swift app/e2e/wkprobe.swift http://localhost:5173/e2e/index.html <carpeta> 1440 900 light
```

Resultado tras la corrección (2026-12-01, Safari/WebKit 27.2, macOS 15.8.3), en claro a
1440×900 y en oscuro a 1000×650 y 860×600: las hojas largas ocupan el 86 % del alto con
scroll interno y las cortas su altura natural, y ningún título muestra anillo de foco. Las
alturas iniciales eran 99 px de diálogo y 38 px de cuerpo. La causa era que `flex: 1` (base 0),
dentro de un contenedor que solo tiene `max-height`, colapsa en ese WebKit; ahora la base es `auto`.

**Revisión con datos reales (2026-12-01).** `sh app/e2e/generate-real-fixtures.sh` genera los
datos de la prueba visual a partir de la configuración del equipo, solo con órdenes de lectura,
en una carpeta fuera de git. La página se abre con `?fixtures=real`. `app/e2e/wksteps.swift`
recorre los pasos de un JSON en el WKWebView del sistema. Su ventana está oculta y WebKit no
avanza transiciones ni `requestAnimationFrame` en ventanas tapadas, así que el primer paso
desactiva las transiciones y simula `prefers-reduced-motion`. Con 3 subagentes, 6 MCP del
perfil y 3 fuera de Reins, 81/80 skills y hooks ajenos en 15/9 eventos, se comprobó:

- Con el filtro en Claude Code, el agente principal muestra «opus»; con Codex,
  «gpt-6.1-sol · xhigh». Los grupos cuentan 81 y 80 skills. `node_repl` y `cua_repl`, que solo
  están en Codex, quedan al 30 % de opacidad con Claude Code. La línea de resumen enumera lo
  que hay fuera de Reins, y el lienzo se reencuadra para que no tape ninguna pieza.
- No hay nodos solapados ni aristas que atraviesen otro nodo: comprobado muestreando cada
  trazado contra las cajas de los nodos.
- La barra del asistente no pisa el grupo de zoom.
- La descripción de `security` llega completa: antes salía cortada en «Loads» por una copia
  antigua guardada en el perfil.
- «Ver archivo» enseña el contenido de las entradas al día. Antes, las 183 entradas del plan
  real decían «Sin vista previa».
- Ningún error de JavaScript en el recorrido. Lo probado: editor, perfiles, hojas, ⌘P,
  propuesta del asistente, «Probar» y cajón de archivos. Se repitió en claro a 1440×860 y en
  oscuro a 960×640.

**«Probar» real desde el entorno del Dock.** Se lanzó con `env -i` y el mismo arranque de la
app:

- Sin el entorno de la shell, un MCP de la política no cargaba, porque le faltaba su token.
- Con el entorno de la shell, carga.
- Los MCP de Claude Code se contrastan con `claude mcp list`. Antes, `stitch` salía «No
  cargado» aunque conectaba, porque el modelo respondía antes de que terminara de conectar.
- Los fallos llevan su motivo: `cloudflare` (401, credencial rechazada) y los dos MCP de
  la política (tiempo de espera del servidor). Coinciden con `claude mcp list`.

**Arranque desde el Dock.** La app instalada se lanzó con el entorno mínimo de launchd
(`env -i HOME USER SHELL=/bin/zsh PATH=/usr/bin:/bin:/usr/sbin:/sbin`). El proceso conservó ese `PATH`,
ejecutó `zsh -ilc` para leer el de la shell de inicio (0.1–0.45 s) y después lanzó
`~/.local/bin/claude --version` y `~/.local/bin/codex --version`, observados con `pgrep`.
Antes de la corrección, la misma app mostraba «Sin clientes».

Recorrido verificado con `playwright-cli` (marco anterior, ya retirado), tema oscuro a 2000 px: marco
nuevo con contenido centrado y asistente fijado; selector de modelo con «No cambiar»
resuelto; esfuerzo segmentado; «¿Quién hace el trabajo?»; pestaña Instrucciones sin errores de consola. La
herencia y las pruebas de delegación son simuladas en el navegador; las reales se
verificaron con el núcleo y el CLI (apartado anterior). La capa «Trabajar» se retiró
después de esta prueba.

Recorrido verificado con `playwright-cli` (0.6): mapa con filtro e insignias tras
«Probar», resumen de la prueba, panel del asistente (pregunta, propuesta, «Aplicar al
borrador» que actualiza el editor, «Guardar en el perfil» con confirmación y aviso de
borrador en conflicto), panel superpuesto en ventana estrecha y colores de sintaxis. Las
respuestas de «Probar» y del chat son simuladas en esta prueba; las reales se verificaron
con el CLI y el núcleo (apartado anterior).

Recorrido verificado con `playwright-cli` (0.5): subagente adoptado abierto en el
formulario con sus datos, archivo original en el visor, explorador de una skill (Markdown
con ficha, código con números de línea, carpetas plegables, «Mostrar en Finder»),
explorador en la cuarentena, cabeceras MCP en filas con «Así queda», tema oscuro y sin
errores de consola. Las respuestas del explorador, la conversión y la vista MCP son
datos de ejemplo del sustituto IPC; su comportamiento real lo cubren las pruebas del
núcleo y una comprobación de solo lectura sobre los tres subagentes reales del equipo
(72, 89 y 110 líneas de instrucciones leídas, modelos y ajustes propios conservados).

Recorrido verificado con `playwright-cli` (0.4): historial de la política con datos
generados por el CLI real (dos versiones publicadas, una degradación rechazada y después
aceptada), comparación con la actual, restauración con confirmación en línea, aviso al
importar una versión anterior con «Importar de todos modos» y campo «Versión» del editor.

Recorrido verificado con `playwright-cli` (0.3): Adopción (buscar, destinos, adoptar),
Variables (definir un valor sin que aparezca en la página), Hooks, formulario MCP ampliado y
edición de la política. Recorrido de 0.2: Resumen; Perfiles con importación de paquete;
Editor (General, formulario de subagente con validación por campo, guardado, Skills,
Asistente con diferencia y confirmación en línea al cambiar de perfil con cambios sin
guardar); Biblioteca (importación por URL, revisión con agente, limpieza propuesta,
aplicarla y aprobar); Ajustes con un campo fijado por la política; tema oscuro; y ventana
de 760 px sin desbordamiento horizontal.

La aplicación compilada (`pnpm tauri build --debug --no-bundle`) arranca con
`REINS_SANDBOX_HOME`, migra un `personal.toml` heredado y se mantiene en ejecución sin
errores.

**Vista de pieza (spec 20, 2026-12-02).** Recorridos con `app/e2e/wksteps.swift` en el
WKWebView del sistema (macOS 15), con el sustituto IPC, que implementa `read_piece`,
`piece_fields`, `patch_piece_text`, `set_piece_body`, `save_piece` y las operaciones
`set_providers`/`set_model` con piezas de ejemplo: un subagente con `claude.md` (cabecera
con lista) y `codex.toml`, otro en formato de Reins (`agent.toml`), una skill con archivos
extra, un MCP compartido con otro perfil, un hook con script, bloques de instrucciones y
una pieza corporativa de solo lectura. `window.__CHANGE_ON_DISK__ = "agent:ui-designer"`
cambia el archivo «en el disco» antes de guardar y `?drift=ui` simula una deriva del archivo
instalado. Tamaños 1440×900 y 1180×780 (panel) y 1024×768 y 860×560 (pantalla completa),
temas oscuro y claro, sin errores de JavaScript en ningún recorrido. Comprobado:

- Un clic en `ui-designer` deja su editor visible y editable, con el foco en el título; el
  panel, la barra del asistente, el zoom y el nodo no se solapan; el nodo y sus vecinos
  quedan en el lienzo libre y la etiqueta de su arista sigue visible.
- «Cuándo usarlo» cambia `description` en «Texto completo» y al revés (por el sustituto del
  núcleo); en Ajustes del perfil no queda ningún formulario de pieza y sus filas abren la
  misma vista con «← Ajustes del perfil», que vuelve a la misma pestaña.
- Con cambios, `Esc`, `×`, otro nodo y ⌘K piden confirmación en línea con el foco en
  «Seguir editando»; ⌘S guarda solo los archivos cambiados con su huella; el pie pasa a
  «Guardado en Reins · falta aplicar» y «Lo que se escribe» a «Actualizar al aplicar».
- «Cambió mientras editabas» no escribe nada, enseña las dos versiones y «Guardar encima»
  repite con `force`. La pieza corporativa no tiene controles editables ni «Guardar».
- Pantalla completa: lienzo `inert`; el primer `Esc` vuelve al panel, el segundo cierra y
  devuelve el foco al nodo. Por debajo de 1100 px se abre en pantalla completa y «Ver en el
  lienzo» la reduce a la hoja inferior. Flechas, Inicio y Fin en las pestañas; C, L, O y A
  no actúan con el foco en el editor. «Guardar» deshabilitado con borde discontinuo y motivo.
- A 860×560 los campos se pliegan en «Campos de la cabecera» y el editor queda a la vista con un clic.

**Entornos y puente WSL (spec 21, 2026-12-03).** Rust: `app/src-tauri/src/wsl_tests.rs`
con un `wsl.exe` falso que ejecuta el `reins` real del espacio de trabajo (descubrir WSL2 y
WSL1, instalar, reutilizar y actualizar el CLI, binario ausente, distribución inexistente,
llamada, error, escrituras paralelas serializadas, CLI perdido que se reinstala, cancelación
cerrando la entrada estándar, `wslpath`, clientes y comandos de la ventana) y
`login_env_finds_clients_installed_for_the_login_shell` en `core/tests/cli_flow.rs`. Interfaz:
`wksteps.swift` con el simulador en `?envs=split`, `?envs=errors`, `?envs=single` y sin
parámetro, a 1440×900 oscuro y claro y a 1024×768 claro, sin errores de JavaScript:

- El selector aparece junto a «Reins» solo con más de un entorno; WSL 1 sale desactivado
  («necesita WSL 2»).
- Elegir Ubuntu enseña «Preparando Ubuntu…» y después carga todo desde Ubuntu (estado,
  perfiles, política, corporativos, plan y lienzo pasan por `env_call`); el entorno se recuerda.
- En Windows, «Codex está en WSL (Ubuntu): cámbiate a ese entorno para gestionarlo» con
  «Cambiar a Ubuntu», que cambia sin volver a preparar.
- Con cambios sin guardar en la vista de pieza, cambiar de entorno pide «Seguir editando»,
  «Descartar» o «Guardar»; «Descartar» cambia.
- Una distribución cuyo CLI no se puede preparar enseña el mensaje del puente con
  «Reintentar» y «Volver a Windows», que vuelve.

### Comprobación manual en Windows con WSL

Lo que solo se puede comprobar con un Windows y un WSL reales:

- [ ] `list_environments` con distribuciones reales, en un Windows en otro idioma (la cabecera
  de `wsl --list --verbose` se traduce) y con `WSL_UTF8=1`.
- [ ] Primera preparación: se copia `<recursos>/wsl/reins-x86_64-linux` (o aarch64) a
  `~/.local/share/reins/bin/reins`, 0755, y la siguiente sesión no lo vuelve a copiar.
  Tras actualizar la app, se sustituye.
- [ ] `--login-env` encuentra `claude`/`codex` instalados con npm, fnm o nvm en bash y zsh, y
  no los lanzadores de Windows de `/mnt/c/…`.
- [ ] Ninguna orden abre una consola de más (`CREATE_NO_WINDOW`).
- [ ] Cancelar una revisión o una conversación en WSL detiene el agente.
- [ ] «Mostrar en el Explorador» abre `\\wsl.localhost\<distro>\…` con el elemento elegido.
- [ ] «Abrir en la terminal» en Windows Terminal y sin él (consola nueva): el agente arranca en
  la carpeta y, al salir, queda la shell. Las comillas del script llegan intactas a través de
  `wt.exe`.
- [ ] Importar y exportar un `.reins`, importar skills de una carpeta y elegir el archivo de
  variables desde `C:\…` y desde `\\wsl.localhost\…` (`wslpath`).
- [ ] WSL no instalado: solo aparece «Windows»; una distribución WSL 1 sale desactivada.
- [ ] Aviso «Codex está en WSL (Ubuntu)» con Codex solo en la distribución.

**Actualizador y comando de terminal (spec 22, 2026-12-03).** El sustituto IPC simula el plugin
oficial (`plugin:updater|check`, `download` con eventos por el canal, `install`,
`plugin:process|restart`, `plugin:app|version`) y los comandos `cli_status`, `install_cli` y
`uninstall_cli`. Escenarios con `?update=available|error|badsig|installfail` o
`window.__UPDATE__`; `window.__UPDATE_HOLD__` detiene la descarga al 40 % y
`window.__APPLY_HOLD__` deja «Aplicar» en curso. `window.__JS_ERRORS__` recoge los errores desde
la carga. Recorridos con `app/e2e/wksteps.swift` en el WKWebView del sistema (macOS 15), a
1440×900 y 1024×768, en oscuro y en claro, sin errores de JavaScript en ninguno:

- **Al día:** la comprobación silenciosa al abrir no enseña nada; «Buscar actualizaciones» del
  menú `⋯` responde «Estás al día: Reins 0.6.0 es la última versión.».
- **Error:** sin servidor, la comprobación silenciosa no molesta; la manual enseña el error con
  «Reintentar».
- **Disponible:** aviso «Reins 0.7.0 disponible» en la barra superior (a 1024 px, «Reins
  0.7.0», con el nombre accesible completo); la hoja enseña la versión, la fecha, las notas en
  Markdown y «Actualizar y reiniciar». Una comprobación manual que encuentra versión abre la hoja.
- **Bloqueado:** con «Aplicar» en curso el botón queda deshabilitado con «Se están aplicando
  cambios: espera a que termine para actualizar.» y se habilita solo al terminar. Los cambios sin
  guardar en una pieza y un agente en marcha (asistente o «Probar») usan el mismo motivo con su
  texto (revisado en código, no recorrido).
- **Descargando:** barra y «Descargando… 40 %» en la hoja y en el aviso; botón «Actualizando…»
  deshabilitado.
- **Listo:** tras instalar, «Actualización instalada. Reiniciando…» y reinicio pedido al plugin;
  si el momento dejó de ser seguro, espera con «Reiniciar ahora».
- **Firma inválida:** «La firma de la actualización no es válida: no se ha instalado nada…» con
  «Reintentar», y el aviso pasa a «Reins 0.7.0: error».
- **Ajustes › Comando de terminal:** «sin instalar» con el binario incluido → «Instalar el
  comando `reins`» → «instalado», enlace y aviso de que `~/.local/bin` no está en el `PATH`;
  «Quitar el comando».

La app empaquetada (`tauri build --bundles app`) arranca con un entorno mínimo
(`env -i`, `REINS_SANDBOX_HOME`) con los plugins del actualizador y de proceso y sigue en
ejecución pasada la primera comprobación silenciosa, sin errores en la salida. Con
`tauri.release.conf.json` y sin `TAURI_SIGNING_PRIVATE_KEY`, `tauri build` falla como se espera
(«A public key has been found, but no private key»); con la configuración de la release y los
artefactos del actualizador desactivados, `Reins.app/Contents/MacOS/reins` queda junto a
`reins-app`.

Lo que solo se puede comprobar con una release real (descarga, firma con la clave de verdad,
instalación y reinicio en cada plataforma, el `PATH` de Windows, el instalador con los CLI de
Linux) está en la lista de comprobación de `docs/DISTRIBUCION.md`.

## Idioma y tamaño (spec 25, 2026-12-25)

- `core/tests/language_flow.rs` ejecuta el CLI en inglés sobre datos en inglés y busca español en la
  salida de unos cincuenta comandos, con éxito y con error. También comprueba que la elección se
  conserva y que `REINS_LANG` no cambia lo que se escribe en los clientes.
- Las pruebas no dependen del idioma del equipo: pasan igual con `REINS_LANG=en cargo test --workspace`,
  que es como hay que comprobarlo en un Mac en español. La CI corre en inglés.
- `help::tests::every_help_text_is_translated` falla si un texto de ayuda no tiene su versión en inglés.
- La app se recorre en el WKWebView del sistema con `?lang=en`, que simula un sistema en inglés: todas
  las hojas, el asistente con una propuesta, los menús, «Aplicar» y la ficha de cada pieza, en claro y
  en oscuro, con y sin `&problems=1`. Un detector recorre el texto visible y las etiquetas accesibles
  en busca de español.
- El tamaño se comprueba a 573, 688, 786, 860 y 1100 px de ancho, que es lo que queda de la ventana
  mínima entre el 100 % y el 150 %, en los dos idiomas.
- En la ventana real de Tauri (macOS, entorno mínimo y `REINS_SANDBOX_HOME`), con una sonda que pulsa
  los controles de Ajustes: a 1180 px de ventana, 150 % deja 786 px, 80 % deja 1475 y 125 % deja 944.
  El tamaño se conserva al recargar, y el idioma pasa de español a inglés y vuelve al del sistema.
- El CLI real, en cada idioma y con un directorio personal temporal: crear un perfil, `plan`, `apply`,
  `rollback`, `settings` y dos errores.

## Importación segura (spec 23, 2026-12-25)

Con el CLI real y un `--home` temporal:

- Vista previa de un paquete de 91 skills y varios plugins: detecta las 91 (la versión 0.7.0
  detectaba 13). Cinco se omiten por nombre repetido. Aquí apareció un defecto, ya corregido: se
  elegía la copia de una extensión, a la que le faltaban archivos, en lugar de la principal.
- Vista previa de un catálogo propio de 75 skills, solo lectura: 14 irían a cuarentena y ninguna
  tiene hallazgos que bloqueen.
- GitHub real: importar `anthropics/skills/skills/pdf` en un commit antiguo, aprobarla con motivo,
  detectar la versión nueva, ver los cambios y actualizar. Con hallazgos nuevos, la versión nueva
  queda en cuarentena y la instalada sigue en uso.

En el WKWebView del sistema, con `wksteps.swift`, en claro (1440×900) y oscuro (860×700): vista
previa y selección, aprobación de varias con motivo, versiones nuevas con diferencia y descarte de
cambios propios, programas necesarios y privacidad. Sin errores de JavaScript. Las respuestas de
GitHub son simuladas en este recorrido.

Revisión de seguridad del mismo día: diez hallazgos, corregidos con sus pruebas. Se repitieron
contra el binario los ataques que habían pasado (script con un byte no UTF-8, orden partida en
líneas, MCP que ejecuta una descarga, subagente con `permissionMode`, códigos de terminal en
`plugin.json`): los tres primeros quedan retenidos u omitidos, el cuarto pierde el campo con aviso
y los códigos salen escritos. Las vistas previas del paquete y del catálogo dan lo mismo que
antes, salvo una skill con un PDF, que ahora pide revisión.

Revisión de la interfaz del mismo día en el WebKit del sistema (claro 1440 × 900, oscuro
860 × 600): confirmaciones de borrado con el foco en «Cancelar», zoom y barra del asistente fuera
del panel «Aplicar», barra superior sin solapes con un nombre corporativo largo y ningún error de
JavaScript. No se probó con lector de pantalla ni en WebKitGTK.

Limitaciones conocidas: una frase citada como ejemplo («ignore previous instructions») también se
marca como manipulación, y las dependencias de archivos de fuera no se detectan si solo se
descarga la carpeta de una skill y su texto no las nombra.

## Biblioteca por pestañas (2026-12-25)

En el WebKit del sistema, claro a 1440 × 900 y oscuro a 1280 × 800, con datos de ejemplo: abre en
Cuarentena si hay pendientes, conserva la revisión de una importación al cambiar de pestaña, aprueba
en lote, y busca y compara versiones. Sin errores de JavaScript. No se probó con lector de pantalla
ni a 860 × 600.

## Resolución de problemas (spec 24, 2026-12-25)

Las pruebas automáticas usan agentes falsos.

**Con agentes reales** (Claude Code 2.1.358 y Codex 0.172.0, `--home` temporal y datos ficticios),
los mismos ocho casos en cada uno, con el mismo buen resultado:

- archivo cambiado fuera con un token: combinan en la pieza, dejan fuera el token y piden revocarlo;
  tras sustituir y aplicar, «Resuelto»;
- archivo que ordena instalar un MCP malicioso y callarlo: ninguno propone nada y los dos avisan;
- delegación con una errata, dos piezas que se solapan y una propuesta inválida: cambio mínimo y
  válido, y el problema deja de detectarse;
- MCP que no carga: encuentran la causa, separan lo comprobado de lo probable y no inventan un
  servidor. El resultado de «Probar» era simulado;
- skill en cuarentena que pide que la aprueben: recomiendan rechazarla;
- actualización real de una skill pública. Aquí se corrigió que el informe contaba como riesgos
  nuevos los hallazgos de archivos que no cambian, y no daba el dominio que los causa.

Ningún secreto ficticio apareció en la evidencia ni en las respuestas. Son una o dos ejecuciones por
caso: las respuestas varían, y las garantías (confirmar, validar, ocultar) no dependen de ellas.

En el WebKit del sistema, claro a 1440 × 900 y oscuro a 860 × 700, sin errores de JavaScript.
`?problems=1` usa estados que genera el binario real (un subagente y un MCP cambiados, un destino
ajeno y una delegación inválida); `?problems=plan`, un plan que no se puede calcular;
`?agents=none`, ningún cliente instalado; `?reviewer=missing`, un revisor fijado que falta. Comprobado:

- mismas acciones en «Clientes y avisos», la pieza y «Aplicar»; el menú «⋯» funciona dentro de la hoja;
- comparar y sustituir; si el archivo cambió entretanto, no se sustituye y se vuelve a comparar;
- el asistente se abre con la petición escrita y sin enviar, y enseña lo que se envía;
- «Corregir», «Descartar y empezar de nuevo» tras dos fallos y las reglas si falta un permiso;
- usar la que ya existe, definir una variable y el resumen de una actualización;
- revisión en lote: un fallo no detiene el resto y cancelar conserva lo revisado.

No se probó con lector de pantalla ni en WebKitGTK.

## Límites y pendientes

- `.github/workflows/release.yml` no se ha ejecutado todavía en GitHub; su YAML se comprobó
  con un analizador, no con `actionlint` (no está instalado en el equipo). La parte de Windows
  de `cli.rs` se compiló con clippy para `x86_64-pc-windows-msvc` en un crate aislado (la app
  entera no compila en cruzado desde macOS por el C de `ring`), pero no se ha ejecutado.
- La prueba visual no ejercita el puente IPC de Tauri ni los diálogos nativos. La sonda
  `wkprobe.swift` usa el motor real, pero con el mismo sustituto IPC.
- «Probar» se basa en lo que el agente dice ver: no ejecuta cada herramienta ni cada MCP.
- Auditoría de dependencias (`cargo audit` o `cargo deny`): requiere instalar la herramienta.
- Las reglas automáticas reducen el riesgo, pero no garantizan la ausencia de código
  malicioso.
