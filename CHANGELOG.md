# Cambios

## 0.8.2 — 2026-12-26

- Dos hooks distintos en el mismo evento ya no se marcan como conflicto: los clientes admiten varios. La
  pieza dice «Junto a» y el aviso queda para el mismo comando registrado dos veces.

## 0.8.1 — 2026-12-25

- macOS: la app lleva el sello completo del paquete. Sin él, macOS podía decir que «está dañada» en vez de
  ofrecer «Abrir igualmente».

## 0.8.0 — 2026-12-25

### Idioma y tamaño (spec 25)

- Reins está en español y en inglés: la app, la ayuda y los mensajes del CLI, y los errores. Sigue el
  idioma del sistema y se puede elegir en Ajustes o con `reins settings set language es|en|system`.
  `REINS_LANG` lo cambia en una sola ejecución.
- «Tamaño de la interfaz» en Ajustes, del 80 % al 150 %.
- Con la ventana estrecha, el filtro de clientes baja a una segunda línea y el asistente ya no tapa el
  zoom del lienzo.
- Una política sin versión se archiva como `unversioned`.

### Resolución de problemas (spec 24)

- «Clientes y avisos», la pieza y «Aplicar» muestran los mismos problemas, cada uno con acciones que
  funcionan. `reins problems` da la misma lista y termina con 2 si algo impide aplicar.
- El asistente recibe la evidencia del problema: errores de validación, archivos cambiados fuera,
  conflictos y resultados de «Probar». Antes solo conocía los conflictos entre piezas.
- Los secretos de los archivos de los clientes se ocultan antes de enviarlos, y «Ver lo que se envía»
  enseña el texto exacto. Un archivo con una clave privada no se envía.
- Un destino que nunca fue de Reins ya no dice «Cambió fuera»: se puede usar el que existe, usar el
  de Reins con respaldo o no instalar la pieza en ese cliente.
- «Sustituir por la versión de Reins» solo actúa sobre lo que se comparó. «Dejarlo y no gestionarlo»
  olvida un archivo sin tocarlo.
- Si no se puede calcular qué cambiaría, se ve el error. Antes parecía que no había cambios.
- Una propuesta inválida se puede devolver con «Corregir», y tras guardar se dice si el problema
  quedó resuelto.
- La cuarentena respeta el revisor de «Ajustes» y revisa varias skills a la vez; una actualización
  se puede resumir con un agente.
- El asistente no cambia de agente si lo fija la política, y pide confirmación siempre que haya leído
  contenido ajeno.

### Biblioteca (spec 23)

- La importación recorre todo el árbol: encuentra las skills y los plugins a cualquier
  profundidad y lee los componentes que declara `plugin.json`. Antes, en un paquete con varios
  plugins, solo detectaba una parte sin decirlo.
- Vista previa (`--dry-run` y «Ver qué trae») y selección de skills (`--only`, `--exclude`,
  `--skills-only` y casillas en la app).
- Los subagentes importados conservan todos los campos de su cabecera, como `tools`: perderlo
  daba todas las herramientas a uno de solo lectura.
- Se avisa de los hooks, comandos y demás componentes de un plugin que Reins no instala, y de las
  skills que usan archivos de fuera de su carpeta.
- Cada skill guarda su licencia, su plugin y, desde GitHub, el commit exacto. Una lista de
  archivos recortada por GitHub se rechaza.
- `reins library outdated` y `update`, y «Buscar versiones nuevas» en la app: enseñan los
  cambios, no pisan los tuyos sin pedirlo y pasan por el mismo análisis.
- Las aprobaciones se recuerdan por contenido, con un motivo opcional, y se aprueban varias
  skills a la vez.
- Reglas nuevas: código remoto que se ejecuta al descargarlo y texto oculto. Los hallazgos se
  agrupan por archivo.

### Seguridad (revisión del 2026-12-25)

- Un byte que no es UTF-8 ya no desactiva el análisis de un script. Lo que no es texto ni una
  imagen, fuente, audio o vídeo reconocido pide revisión.
- Los MCP de un plugin pasan por las reglas, y se enseña qué ejecutan, a dónde se conectan y qué
  variables reciben.
- Los subagentes de un plugin se importan sin `permissionMode`, `mcpServers` ni `hooks`, igual que
  hace Claude Code.
- La manipulación del agente se busca en todos los archivos, y las reglas reconocen órdenes
  partidas en líneas, intérpretes con ruta, descargas en dos pasos y más formas de texto oculto.
- Se instala exactamente lo que se enseñó en la vista previa, al importar y al actualizar.
- Las descargas exigen `https` también al redirigir, tienen tiempo máximo y se pueden cancelar.
- El CLI escribe a la vista los caracteres de control de los textos ajenos.
- Los hallazgos dicen qué los causa (el dominio, el comando), y el asistente ya no elige entre
  varias skills en cuarentena con el mismo nombre.

### Perfiles

- Sección `[privacy]`: apaga la telemetría, los informes y el tráfico no esencial de los
  clientes. Lo que apaga la política no se puede volver a encender desde el perfil.
- «Programas necesarios» en Variables y en `reins env list`: qué usan los MCP, los hooks y las
  skills, y qué falta por instalar.

### Interfaz

- Icono nuevo: una rienda cosida que se dobla en R, en bronce sobre negro.
- «Biblioteca» se divide en Cuarentena, Aprobadas e Importar, y se abre en lo que espera una
  decisión. Las opciones menos usadas quedan plegadas.
- Quitar una variable del almacén y eliminar una skill piden confirmación en el mismo sitio. Antes
  se borraban con un clic.
- Al abrir «Aplicar», el zoom y la barra del asistente se apartan en vez de quedar debajo.
- En ventanas estrechas, el filtro de cliente ya no tapa el menú corporativo; los nombres largos se
  recortan.
- Casillas de 16 px que se distinguen en oscuro, y textos de ejemplo con contraste suficiente.
- Las cargas enseñan el tiempo transcurrido a partir de 2 s, sin indicador giratorio, y campos,
  avisos y botones siguen los valores de `DESIGN.md`.

### Prueba visual

- El generador de datos y el sustituto de Tauri vuelven a funcionar con las composiciones y los
  entornos, y `wksteps.swift` usa un almacén propio por ejecución.

### Seguridad (revisión del 2026-12-11)

- `serde_json` 1.0.157: corrige RUSTSEC-2026-0649, RUSTSEC-2026-0650 (desbordamiento de pila al
  analizar JSON hostil) y RUSTSEC-2026-0659. También se actualizan `serde`, `sha2` y
  `pin-project-lite`, retiradas de crates.io.
- La CI ejecuta `cargo audit` y falla con vulnerabilidades.
- La clave de firma del actualizador está solo en el *environment* `release` (etiquetas `v*`):
  únicamente la recibe el build de una etiqueta; las ejecuciones manuales construyen sin firmar.
  La release instala las dependencias del frontend sin scripts (`--ignore-scripts`).
- Cada archivo de la release lleva un certificado de procedencia (`gh attestation verify`).
  Releases inmutables, etiquetas `v*` y `main` protegidas, y acciones fijadas por SHA
  obligatorias.
- La adopción solo toma un enlace de `CLAUDE.md` o `AGENTS.md` si lleva a las instrucciones
  adoptadas, y el plan dice adónde apuntaba el enlace que sustituye.

## 0.7.0 — 2026-12-11

### Código abierto

- Reins es código abierto con licencia doble `MIT OR Apache-2.0` (`LICENSE-MIT`,
  `LICENSE-APACHE`, campos `license` de los manifiestos). El repositorio público
  `jehicoob/reins` empieza con un historial nuevo.
- Las releases se publican en el mismo repositorio con el `GITHUB_TOKEN` del run
  (`contents: write` solo en el job `publish`); desaparecen `jehicoob/reins-releases` y el
  secreto `REINS_RELEASES_TOKEN`. El actualizador consulta
  `https://github.com/jehicoob/reins/releases/latest/download/latest.json`.
- Las capturas PNG de las propuestas de diseño no se publican.

### Correcciones en Windows y Linux (primera ejecución de la CI)

- La carpeta personal sale de `HOME` o, si falta, de `USERPROFILE` en todas partes, y las rutas
  se muestran con `~/` y `/` también en Windows.
- Al adoptar, un enlace de archivo donde Reins escribe un archivo (`CLAUDE.md` o `AGENTS.md` en
  Windows, o instrucciones combinadas) se registra como propio y el plan lo sustituye con
  respaldo, sin conflicto (spec 21).
- Los scripts de hooks se expanden con el separador de la plataforma.
- Lanzar un agente reintenta si el ejecutable está ocupado (`ETXTBSY` en Linux).
- `.gitattributes` fija LF: lo que el binario incluye del repositorio es igual en Windows.
- La suite completa pasa en macOS, Linux y Windows; la CI ejecuta `cargo test` con
  `--no-fail-fast`.

### Distribución y actualizaciones (spec 22)

- Actualizador con los plugins oficiales `tauri-plugin-updater` 2.14.1 y
  `tauri-plugin-process` 2.4.0 (y `@tauri-apps/plugin-updater`/`plugin-process`): comprueba
  `latest.json` de las releases al abrir y cada 12 horas, en silencio, y solo instala paquetes
  firmados con la clave de `plugins.updater.pubkey` (cómo se generó, en
  `docs/DISTRIBUCION.md`). Permisos mínimos:
  `updater:allow-check`, `allow-download`, `allow-install` y `process:allow-restart`.
- Aviso discreto en la barra superior («Reins X disponible», progreso de la descarga, «Reiniciar
  para actualizar», error) y hoja con versión, fecha, notas y «Actualizar y reiniciar».
  «Buscar actualizaciones» en el menú `⋯` y en «Ir a…» («Estás al día» o el error). No se
  instala mientras se aplica, con cambios sin guardar en una pieza o con un agente en marcha: el
  botón dice qué falta.
- El comando `reins` va dentro de la app (`bundle.externalBin` en la release). Ajustes ›
  «Comando de terminal»: en macOS y Linux, enlace `~/.local/bin/reins` (aviso si no está en el
  `PATH`; en un AppImage, a una copia estable que se renueva al abrir); en Windows, la carpeta de
  la app en el `PATH` del usuario (`HKCU\Environment`, con PowerShell y sin `setx`). Nunca
  sustituye un `reins` ajeno. Comandos de la ventana `cli_status`, `install_cli` y
  `uninstall_cli`.
- `.github/workflows/release.yml`: valida con `ci.yml`, construye macOS (Apple Silicon e Intel),
  Windows (NSIS y MSI, con los CLI de Linux como recursos en `wsl/`) y Linux (AppImage y `.deb`),
  el CLI de Linux estático (musl) para x86_64 y aarch64, y publica en las releases del
  repositorio como borrador y después release, solo con `REINS_PUBLISH_RELEASES=true` y una etiqueta
  `vX.Y.Z` que coincide con la versión. Acciones fijadas por SHA, permisos mínimos, el job que
  publica sin checkout, nunca sobrescribe y `workflow_dispatch` nunca publica.
- `scripts/release.py` (con pruebas): comprueba versiones y clave pública, recoge los
  artefactos con nombres estables y compone `latest.json`, `RELEASE_NOTES.md` (sección de la
  versión de este archivo), `build-info.json` y `SHA256SUMS.txt`.
- `createUpdaterArtifacts` y `externalBin` viven en `tauri.release.conf.json` (solo CI): la
  compilación local sigue sin necesitar claves ni el CLI construido.

### Puente WSL · despachador único (spec 21)

- Módulo `core/src/rpc.rs`: un único despachador (`rpc::dispatch`) con los 74 comandos que
  la interfaz pide a un entorno, con los mismos nombres y claves JSON que los comandos de
  Tauri. Cada argumento se valida por separado: el error nombra la clave que falta, sobra o
  no es válida, y nada se ejecuta hasta que todos son válidos.
- Los comandos de Tauri de la app delegan en ese despachador (sin segunda implementación);
  se conservan el cerrojo de escrituras al catálogo y la señal de cancelación compartida.
  Los comandos propios de la ventana (`reveal_path`, `open_terminal`, `image_from_path`,
  `cancel_agent`) siguen en la app y el despachador los rechaza con un error claro.
- Subcomando `reins rpc`: lee una petición `{"command", "args"}` de la entrada estándar y
  responde `{"ok": …}` o `{"error": "…"}` en una línea (código 0; 2 si la petición es
  ilegible). Cerrar la entrada estándar cancela los agentes en curso. Respeta `--home`.
- Los argumentos desconocidos ahora se rechazan (antes Tauri los ignoraba).

### Entorno de configuración

- Se retira la capa «Trabajar» (sesiones, chat de harness y terminal integrada): Reins se
  centra en ser el entorno de configuración personal y corporativo, con su asistente.
- **Lienzo** (camino A del rediseño, `DESIGN.md`): Reins abre en un grafo propio (SVG y
  HTML, sin React Flow) con el agente principal, instrucciones, subagentes, skills, hooks,
  MCP y plugins. Solo se marcan las excepciones (conflicto, «Gana la política»,
  «Propuesta», «Cambió fuera», variable que falta). Arrastrar con ajuste a 8 px, zoom con
  gesto o ⌘±, encajar, «Ordenar», capas (C), vista de lista accesible (L) e «Ir a…» (⌘P).
  Las posiciones se guardan por perfil en `canvas.json` y nunca se exportan.
- Inspector con la ficha de cada pieza y una acción primaria según su marca; panel
  «Aplicar» con el diff de cada archivo; cajón «Archivos» con lo que se escribe, la vista
  previa de una propuesta y la comparación con el disco; el resto de vistas pasan a hojas.
- Tipografía Mona Sans y Geist Mono incluidas en la app (OFL, subconjunto), tokens claro y
  oscuro de baja saturación y transiciones con rama de movimiento reducido.

### Vista de pieza · núcleo (spec 20)

- Módulo `core/src/piece.rs` y comandos `read_piece`, `piece_fields`, `patch_piece_text`,
  `set_piece_body` y `save_piece`: la pieza se lee del catálogo que le corresponde en el
  perfil o la política, con sus archivos (el nativo principal primero), su uso en el perfil,
  los otros perfiles que la usan y si cada cliente la recibe tal cual.
- Los campos de la cabecera se sincronizan en el núcleo: YAML editado por líneas
  (conserva orden, comentarios y claves desconocidas) y TOML con `toml_edit`. Una cabecera
  rota se informa con su línea, sin fallar.
- Guardado por pieza validado con las reglas de carga, con detección de cambios hechos
  mientras se editaba (y «Guardar encima»), respaldo en `backups/piece-<marca>/`, escritura
  de todo o nada, índice de la biblioteca al día y versión de la política al guardar una
  pieza corporativa desde `@policy`. Las piezas corporativas son de solo lectura en un
  perfil personal.
- `edit_composition` admite `set_providers` y `set_model`; `set_model` se niega si el
  subagente tiene archivo nativo para ese cliente.
- El lector de frontmatter ya no parte por las comas que van entre comillas en una lista en
  línea (`tools: ["Bash(git, ls)"]`).

### Vista de pieza · interfaz (spec 20)

- Un clic (o `Intro`) en un nodo abre la **vista de pieza** en lugar del Inspector: panel de
  640/560 px a la derecha, pantalla completa a demanda (y por defecto por debajo de 1100 px),
  con el nodo resaltado y sus vecinos a la vista. Pestañas Archivo · En este perfil · Lo que
  se escribe; variantes para el agente principal (Ajustes), las instrucciones (lista
  ordenable), los grupos, lo que está fuera de Reins y los conflictos.
- Una sola fuente por pieza: los campos son la cabecera del archivo y se sincronizan con el
  texto a través del núcleo; nuevo `CodeEditor` con números de línea y error por línea.
  Guardado explícito (⌘S) con «Cambió mientras editabas», confirmación en línea al salir
  con cambios y «Guardado en Reins · falta aplicar».
- «Editor» pasa a llamarse **Ajustes del perfil**: sus pestañas de piezas son listas que
  abren la vista con «← Ajustes del perfil»; se retiran los formularios de subagente, MCP,
  hook y skill y la parte del agente principal de General.
- `Tabs` accesibles (flechas, tabindex itinerante, `aria-controls`); iconos de pantalla
  completa; `usePieceFiles` compartido con el cajón de archivos.
- «En este perfil» se guarda en la misma operación que el archivo (`save_piece` con
  `edits`): si algo falla, los archivos vuelven a su versión anterior.
- En ventanas bajas (< 640 px de alto) los campos de la cabecera se pliegan para que el
  editor quede a la vista con un clic. Nota «Tienes una versión personal» en piezas
  corporativas; «Abrir ‹pieza›» en las propuestas del asistente y tras conectar; lista de
  bloques junto al bloque de instrucciones en pantalla completa.

### Pruebas

- Cobertura mínima obligatoria del 95 % de líneas en todo el Rust, medida con
  `cargo llvm-cov --workspace --fail-under-lines 95`: del 68,9 % al 98,8 % (99,25 % solo
  código de producción), con 461 pruebas. Nuevas pruebas del CLI con el binario real, de los
  comandos de la app con `tauri::test` y del asistente con agentes falsos.

### Perfiles modulares (spec 19)

- **Catálogo de piezas**: skills, subagentes, MCP, hooks (con sus scripts) e instrucciones
  viven en `~/.config/reins/catalog/` (y en el de cada corporativo). Todo lo que llega a
  Claude Code y Codex sale de la carpeta de Reins.
- **Composición (esquema 2)**: cada perfil nombra sus piezas y declara qué se conecta a cada
  subagente (skills precargadas, MCP y hooks propios), en quién delega y su contrato.
- **Migración automática**, una vez y con respaldo: copia al catálogo lo que estaba fuera
  (por ejemplo `~/skills-propias`) y convierte los perfiles. En una copia de la configuración
  real dio 162 cambios, todos de destino de enlaces, y 0 diferencias de contenido en los
  clientes.
- **Varios perfiles corporativos** con uno activo o ninguno, cada uno con su catálogo e
  historial, creados en Reins o importados. Selector en la barra superior y
  `reins policy list|create|activate|deactivate|delete`.
- **Traducción a los clientes**:
  - Claude Code: `skills`, `mcpServers` y `hooks` en el archivo del subagente,
    `disallowedTools: Agent` en los que no delegan y `Agent(...)` si enumeran herramientas.
  - Codex: `[[skills.config]]` para desactivar en los demás roles las skills exclusivas, y
    `agents.max_depth`.
  - En los dos, sección «Contrato» en cada subagente y bloque «Delegación» en el
    orquestador.
- **Desactivar es quitar**: ya no se escribe `enabled = false` en los clientes.
- **Comprobaciones del núcleo**: ciclos y profundidad de la delegación (3 en Claude Code),
  referencias, piezas sin conectar y avisos de lo que un cliente no puede imponer.
- **Lienzo de composición**: panel «Añadir piezas» (tecla A) para arrastrar piezas al agente
  principal o a un subagente, con alternativa por teclado. Al soltar sobre un subagente, el
  asistente pregunta el objetivo y si la pieza es exclusiva o compartida (y qué hacer en
  Codex), o se conecta directamente. Las aristas de delegación llevan punta.
- **El asistente** edita piezas del catálogo (`agent.toml`, MCP, hooks), crea piezas nuevas
  y propone composiciones en el esquema 2.
- «Probar delegación» comprueba además el formato de respuesta del contrato.
- **Cuándo pregunta el asistente** (spec 19, revisado con la persona): un subagente abre
  siempre el diálogo, también al soltarlo en el agente principal, para proponer cuándo
  delegar en él, su contrato y el cambio en las instrucciones de la capa que se edita (y
  crearlas si no existen). Skills, MCP, hooks e instrucciones sobre el agente principal se
  añaden directamente y el aviso ofrece «Pedir al asistente que ajuste las instrucciones».
- **Piezas en las dos capas**: al conectar una pieza que ya está en la otra capa (o una
  parecida con otro nombre), el diálogo explica qué llega a los clientes, qué depende de
  ella y ofrece quitarla del perfil personal (la referencia, nunca el catálogo).

### Correcciones

- **Seguridad del guardado de piezas** (revisión del 2026-12-02, 2 hallazgos medios y 4 bajos):
  - El script de un hook cuyo comando apuntaba fuera de su carpeta (`{dir}/../…` o un enlace)
    se mostraba y se podía sobrescribir, y su respaldo se escribía fuera de `backups/`. Ahora
    todo lo que la vista o el asistente leen y escriben está contenido en el catálogo tras
    resolver `..` y enlaces, y los respaldos usan solo rutas normales.
  - Guardar una skill enlazada, el script de un hook o un bloque de instrucciones enlazado o
    importado surte efecto al momento: la vista lo avisa antes y, tras guardar, dice «ya está
    activo en los clientes» en lugar de «falta aplicar».
  - El guardado valida la pieza antes de tocar la composición (un rechazo ya no deja copias al
    catálogo corporativo ni perfiles convertidos) y los fallos posteriores son avisos.
  - Respaldos privados (carpeta 0700, archivos 0600) y se conservan los 20 `piece-*` más
    recientes.
  - Escrituras al catálogo serializadas en la app, temporales únicos por escritura y segunda
    comprobación del disco justo antes de escribir.
  - Los nombres de pieza de la composición y de sus operaciones deben ser kebab-case (un
    `../` en un bloque de instrucciones ya no puede resolver fuera del catálogo).

- Las tarjetas del asistente seguían ofreciendo «Revisar y aplicar» después de aplicar; ahora,
  sin cambios pendientes, dicen que ya está aplicado.
- Grupos del lienzo (skills, hooks): botón «Con avisos (N)» para ver solo las piezas con
  conflicto, cambio fuera de Reins u otro aviso.
- «Ver archivos» del agente principal incluye ahora, primero, sus instrucciones (`CLAUDE.md`,
  `AGENTS.md`), además del modelo y el esfuerzo.

- Una deriva (un archivo de Reins cambiado fuera, por ejemplo por un script de
  sincronización) bloqueaba «Aplicar» sin más salida que «Adoptar», que traía de vuelta la
  versión del disco. Ahora, al compararla, «Sustituir por la versión de Reins» la convierte
  en una actualización; aplicar guarda antes en el respaldo lo que había en el disco.

- **El asistente ya no recorta nada.** Antes enviaba al agente los archivos cortados a
  20 000 caracteres (un `agents.md` de 29 000 llegaba sin el final y una reescritura completa
  lo habría borrado), las instrucciones combinadas a 6 000, las descripciones a 240, solo los
  12 últimos mensajes cortados a 4 000, y revisaba las skills grandes a medias (podía dar por
  limpia una skill leída solo en parte). Ahora todo va entero; lo que no cabe en la petición
  no se envía y se avisa, la revisión de una skill que no cabe se rechaza, y el agente solo
  puede reescribir entero un archivo que recibió completo.

- Quitar una skill de la biblioteca solo comprobaba los perfiles que la declaraban sin
  carpeta: se podía borrar una skill que una composición (esquema 2) seguía usando.
- `reins assistant --save` guardaba el perfil propuesto aunque después rechazara sus archivos
  o acciones, y dejaba un guardado a medias. Ahora es todo o nada.
- Al retirar el último hook de Reins quedaba `"hooks": {}` en `settings.json`.
- Varias pruebas ejecutaban `claude --version` y `codex --version` reales a través del `PATH`
  del sistema; ahora todas usan un `PATH` de búsqueda propio.

- El plan marcaba conflicto («pertenece a otro gestor») cuando un archivo de instrucciones
  aplicado como enlace pasaba a ser un archivo combinado (al añadir instrucciones a la
  política), y al revés. Ahora lo sustituye, y al aplicar siempre quita antes lo anterior.
- La migración borraba la carpeta de skills de la política única antigua y dejaba rotos los
  enlaces que ya tenían los clientes hasta la siguiente aplicación. Ahora la conserva y la
  retira después de aplicar, cuando ningún enlace la usa.
- «anulado agents.…» aparecía con un subagente idéntico en la política y en el perfil: se
  comparaban las rutas de sus archivos nativos (cada catálogo tiene su copia) y no su
  contenido.
- El asistente pedía «pedirlo a quien mantiene la política» también mientras se editaba la
  propia política.

- Soltar en la política corporativa una pieza del catálogo personal (por ejemplo un
  subagente) la guardaba apuntando a un catálogo que la política no lee: no aparecía en el
  lienzo y sumaba un error. Ahora se copia al catálogo corporativo, y un cambio que dejaría
  una referencia rota se rechaza.
- «Añadir a…» ofrecía como destino subagentes que no pertenecen a lo que se edita (en la
  política, los del perfil personal, que se ven en fantasma). Ahora solo lista los propios,
  y soltar una pieza sobre uno ajeno explica a qué hay que cambiar.
- El asistente solo sabía proponer el perfil y respondía «aplícalo tú» para todo lo demás.
  Ahora propone cambios en todo lo que gestiona Reins:
  - archivos de skills, archivos nativos de subagentes, archivo de instrucciones y scripts
    de hooks;
  - biblioteca: importar, aprobar o rechazar la cuarentena y quitar skills;
  - perfiles: crear, activar, borrar y restaurar versiones de la política;
  - seguridad, valores de variables y aplicar.

  Lo propone en un bloque `reins-actions` que el núcleo valida contra el disco y los
  permisos, también al guardar. Se escribe con respaldo, y con versión archivada si toca
  la política.
- Nuevas secciones de reglas, configurables en el perfil o en la política, que gana y las
  bloquea, y desde la hoja «Reglas del asistente»:
  - `[assistant.permissions]`: nueve áreas, todas activas por defecto salvo `security` y
    `apply`;
  - `[assistant.guarantees]`: `confirm`, `hide_secrets`, `content_as_data`, `backup` y
    `preview`. Sin vista previa, la acción `apply` aplica directamente. Sin respaldo, esa
    aplicación queda marcada como irreversible y «Deshacer» se niega, en lugar de
    restaurar otro respaldo.

  `reins assistant --save` hace lo mismo desde el CLI.
- El asistente decía que unas skills del perfil «no eran de Reins» y pedía adjuntarlas.
  Ahora cada pieza de un conflicto le llega con su dueño y su archivo, y si se pregunta
  por conflictos recibe el contenido de esas piezas para proponer el cambio exacto.
- La app abierta desde el Dock no encontraba `claude` ni `codex`: launchd le da un `PATH`
  mínimo sin `~/.local/bin` ni Homebrew. Ahora toma el `PATH` de la shell de inicio
  (límite de 3 s), añade las carpetas habituales y se lo pasa a los agentes que lanza. El
  aviso «Sin clientes» usa el mismo criterio que el núcleo: ejecutable o carpeta.
- Las hojas y los paneles laterales ya no aparecen colapsados en el WebKit de macOS.
- Los agentes que lanza la app (asistente, «Probar», revisión de skills) reciben el entorno
  de la shell de inicio: sus MCP encuentran los tokens aunque Reins se abra desde el Dock.
- **Filtro de cliente**: con Claude Code o Codex elegido, el agente principal muestra solo su
  modelo, los grupos cuentan solo sus piezas y la ficha muestra solo su valor. Una línea de
  estado resume lo que recibe ese cliente.
- El lienzo dibuja también lo instalado **fuera de Reins** (MCP, skills y subagentes del
  inventario, y eventos con hooks ajenos), con su cliente y la opción de adoptarlo.
- Las aristas ya no pasan por detrás de otros nodos. La columna de MCP no se solapa con los
  subagentes, y la barra del asistente no pisa los controles de zoom.
- La descripción de un subagente con archivo nativo es la de ese archivo. Una copia antigua
  del perfil la mostraba cortada y alteraba la detección de solapes.
- «Ver archivo» muestra el contenido de los archivos que ya están al día.
- «Probar» comprueba los MCP de Claude Code con `claude mcp list` y da el motivo de cada
  fallo. El resumen de «Clientes y avisos» ya no cuenta las piezas ajenas como verificadas.

### Asistente que investiga, propone y analiza

- **Conflictos entre piezas** (`reins conflicts`, también en `status`): skills o subagentes
  cuyas descripciones se solapan, hooks del mismo evento (incluidos los que no gestiona
  Reins en `settings.json` y `hooks.json`), servidores MCP duplicados, delegación a un
  subagente que no existe y nombres repetidos entre tipos.
- **Análisis de cada propuesta**, calculado por el núcleo y no por el agente: archivos que
  cambiarían, conflictos que resuelve, introduce o siguen, hallazgos de seguridad de las
  skills nuevas o cambiadas (con decisión obligatoria si hay riesgo), valores que gana la
  política y reglas activas.
- **Reglas del asistente** (`[assistant]` en perfil y política): comprobar seguridad y
  conflictos, agente por defecto, web y reglas propias en lenguaje llano. La política
  puede fijarlas y el perfil no las anula.
- El agente recibe la política, las anulaciones, los conflictos, las reglas con su origen,
  las instrucciones combinadas, lo que Reins no gestiona y un catálogo de peticiones
  previstas; responde con líneas «Seguridad:» y «Conflictos:».
- `reins assistant` admite `--web`, `--skill` (repetible) y `--save`; una petición vacía se
  rechaza sin llamar al agente.

### Configuración que se entiende

- Selector de modelo real con «No cambiar/Heredar» mostrando el valor que se hereda y de
  dónde sale; esfuerzo como control segmentado con el valor resuelto y su cadena.
- «¿Quién hace el trabajo?»: diagrama de delegación, controles Sí/No/No cambiar y pruebas
  reales («¿delega en este subagente?», «¿está desactivada?», «¿pasa tareas a Codex?»);
  `reins verify --delegation`.
- Pestaña «Instrucciones»: cómo se combinan política y perfil, dónde se escribe y el texto
  final que leerá cada cliente.
- Asistente acoplable o superpuesto, con Markdown, historial por perfil y propuestas con
  un resumen legible antes del TOML.
- El asistente lee enlaces y busca en la web (solo lectura), recibe imágenes y ofrece importar enlaces de GitHub a cuarentena para evaluar skills
  con sus archivos reales.
- Importar desde una carpeta de GitHub descarga solo esa carpeta: sirve para repositorios
  grandes; el límite de tamaño explica cómo enlazar la carpeta.
- Filas con una acción visible y un menú «Más»; botones con jerarquía y estados honestos.

### Biblioteca y análisis (auditoría con taste-skill)

- La limpieza con agente sirve para skills grandes: el agente propone reemplazos exactos
  (`edits`, cada uno debe aparecer una sola vez) además de archivos completos y borrados, y
  tiene 10 minutos; los reemplazos que no encajan se rechazan con su motivo.
- `reins library clean --json` devuelve la propuesta en JSON y solo la aplica con `--yes`.
- El análisis ya no marca como ofuscación las imágenes incrustadas (`data:image/…;base64`) y
  la telemetría exige señales reales (paquete, inicialización o dominio), no palabras como
  «amplitude» o «sentry».

### Correcciones de comportamiento

- El esfuerzo del agente principal de Claude Code se aplica (`effortLevel`); antes se
  ignoraba. «Máximo» avisa, porque esa clave no lo admite.
- Desactivar la delegación en Claude Code añade `Agent` a `permissions.deny`, conservando
  las reglas del usuario; antes no desactivaba nada.
- «Claude Code pasa tareas a Codex» activa o desactiva el plugin oficial si está
  instalado; antes solo se comprobaban los requisitos.
- Los archivos base de instrucciones de la política y del perfil se combinan (primero el
  corporativo); antes el personal se descartaba en silencio.

## 0.6.0 — 2026-11-29

### Mapa del harness

- Pantalla «Mapa» (React Flow): agente principal, subagentes con modelo, esfuerzo y
  skills, servidores MCP, skills y hooks; filtro por cliente y clic para editar cada
  pieza.

### Probar

- «Probar con Claude Code/Codex» en el mapa y `reins verify --agent …`: el cliente,
  arrancado en solo lectura, dice qué skills, subagentes y MCP tiene cargados y Reins lo
  compara con lo declarado (verificado, no cargado, manual o ajeno).
- «Abrir Claude Code/Codex en la terminal» en la carpeta elegida.

### Asistente como conversación

- Panel lateral disponible desde cualquier pantalla, con historial: preguntas y cambios
  encadenados, propuestas con diferencia, «Aplicar al borrador» del editor o «Guardar en
  el perfil» con confirmación. Sustituye a la pestaña «Asistente» del editor.
- El asistente funciona también sobre la política corporativa (antes fallaba con
  «no existe el perfil @policy»).

### Explorador

- Colores de sintaxis en scripts y bloques de código de los Markdown.
- «Ver script» en los hooks cuyo comando apunta a un archivo.
- Las filas de subagentes adoptados muestran la descripción completa leída del archivo.
- El mapa y el explorador se cargan bajo demanda.

## 0.5.0 — 2026-11-29

### Ver el contenido

- Explorador de solo lectura en skills del perfil, biblioteca, cuarentena y subagentes:
  árbol de carpetas, Markdown renderizado con su cabecera como ficha, código con números
  de línea y «Mostrar en Finder / Explorador / gestor de archivos».

### Subagentes

- Al editar un subagente adoptado, el formulario se rellena con sus archivos nativos
  (instrucciones, modelo y esfuerzo por cliente); `tools`, `skills`, `sandbox_mode` y el
  resto se conservan como ajustes propios de cada cliente. Si Claude Code y Codex tienen
  instrucciones distintas, se avisa y se conservan las dos.
- El campo de modelo sugiere los modelos ya usados en tu configuración y los alias de
  Claude Code; cada fila muestra modelo y esfuerzo, y la pestaña explica qué es un
  subagente.

### MCP

- Cabeceras HTTP como filas «Cabecera → variable», sugerencias de variables declaradas y
  vista «Así queda» con lo que se escribirá en `~/.claude.json` y `~/.codex/config.toml`.
- Las listas desplegables tienen el mismo aspecto que el resto de campos.

### Correcciones

- La adopción cortaba las descripciones de subagentes y skills escritas en varias líneas
  (por ejemplo, «…IaC reviews. Loads»). El nuevo lector de frontmatter admite escalares
  en varias líneas, bloques `|`/`>` y listas.

## 0.4.1 — 2026-11-29

### Correcciones

- «Configuración» se quedaba en gris con subagentes adoptados como archivos nativos: el
  núcleo omite `providers`, `models`, `args` y `env_vars` cuando están vacíos y la interfaz
  los daba por presentes. Los tipos de TypeScript ahora los declaran opcionales y se
  corrigieron los mismos accesos en las pestañas Subagentes y MCP del editor.
- Los subagentes con archivo nativo muestran «archivo nativo» en lugar de «hereda».
- Si una pantalla falla al mostrarse, aparece el error en lugar de una ventana vacía.

## 0.4.0 — 2026-11-29

### Versiones de la política corporativa

- `version` en `[meta]` (`MAYOR.MENOR.PARCHE`, con sufijo opcional), validada y editable
  en la pestaña General; viaja dentro de los paquetes `.reins`.
- Historial local en `corporate/history/`: cada guardado, importación o restauración
  archiva la política y sus skills; el estado previo sin archivar se conserva como
  `snapshot` y los estados idénticos no se duplican. Sustituye a `policy.toml.prev`.
- Listar, comparar (texto y skills), restaurar y exportar cualquier versión:
  `reins policy history|diff|restore|export-version` y la sección «Historial de la
  política» en Perfiles.
- Importar una política más antigua que la activa se rechaza salvo confirmación
  (`--allow-downgrade` o «Importar de todos modos»); `reins policy inspect` y la
  aplicación leen el paquete antes de importarlo.
- Todas las escrituras de la política pasan por `profile::save_policy_text`, que valida y
  archiva; `reins policy save <archivo.toml>` la expone en el CLI.

## 0.3.0 — 2026-11-29

### Adopción

- `reins adopt` y pantalla «Adopción»: descubre MCP, subagentes, skills, hooks,
  instrucciones, modelo y el `.env` que carga la shell; propone perfil personal, política
  corporativa o ignorar (con prefijo corporativo) y toma el control sin reescribir.
- Probado sobre una copia de una instalación real: 173 destinos adoptados, plan con 0
  cambios y 0 conflictos.

### Variables de entorno

- Almacén privado (`0600`) configurable, incluido un `.env` existente; los valores nunca se
  muestran. Requisitos de MCP, capas (`[[env]]`) y skills; avisos de las que faltan.
- Pantalla «Variables» y `reins env list|set|unset|use-file|shell`.

### Hooks y fidelidad

- Hooks gestionados en Claude Code y Codex que conviven con los de otras herramientas.
- MCP con cabeceras por variable, entorno literal no secreto, `enabled`, cliente y campos
  propios; subagentes como archivos nativos o con campos adicionales; skills por cliente.
- `instructions_file`: instrucciones como enlace a un archivo existente, con las
  instrucciones adicionales en `~/.claude/rules/reins.md` y `developer_instructions`.

### Interfaz

- Edición y creación de la política corporativa en el editor; importación de skills para la
  política; pestañas de Hooks y Variables; resumen de variables pendientes.

## 0.2.0 — 2026-11-29

### Perfiles y política

- Perfiles con nombre en `profiles/<id>/profile.toml`: crear, duplicar, activar, editar,
  eliminar, exportar e importar.
- Política corporativa en `corporate/policy.toml`, importable y exportable con el mismo
  formato; puede fijar los ajustes de seguridad.
- Paquetes `.reins` (ZIP con manifiesto y huellas SHA-256): incluyen el contenido de las
  skills y nunca secretos; se rechazan rutas fuera de la carpeta, enlaces y alteraciones.
- Migración automática de `personal.toml` y `corporate.toml` de la 0.1.

### Biblioteca y seguridad

- Importación desde carpeta, `.zip`, URL `https://` y repositorios de GitHub (con subcarpeta).
- Plugins de Claude Code: skills, subagentes y servidores MCP; los hooks y comandos se
  informan y no se instalan.
- Validación por capas: estructura, reglas automáticas y revisión opcional con agente.
- Cuarentena con decisiones: aprobar, rechazar, revisar con agente y limpieza asistida que
  se vuelve a analizar antes de aprobar.
- Ajustes de seguridad (nivel, scripts, red, dominios, revisión con agente) con campos
  bloqueables por la política.

### Agentes

- Ejecución de Claude Code y Codex sin interfaz, sin herramientas, con límite de tiempo y
  cancelación.
- Asistente que propone el perfil completo y lo muestra como diferencia antes de guardar.

### Aplicación y CLI

- Pantallas nuevas: Perfiles, Editor por pestañas, Biblioteca y Ajustes; selector nativo de
  archivos y carpetas.
- Subcomandos `profile`, `policy`, `library`, `settings` y `assistant`.

## 0.1.0 — 2026-11-29

Primera versión funcional.

### Núcleo y CLI

- Capas corporativa y personal en TOML (esquema 1) con validación estricta de campos,
  nombres y servidores MCP.
- Combinación con precedencia corporativa, origen de cada valor y lista de anulaciones.
  Las instrucciones se suman: primero la corporativa.
- Detección de Claude Code y Codex (binario, versión con límite de tiempo y carpeta) e
  inventario con propietario (Reins o externo).
- Traducción a formatos nativos: `CLAUDE.md`/`AGENTS.md` (bloque delimitado),
  `settings.json` y `config.toml` (modelo y esfuerzo), subagentes `.md`/`.toml`, MCP en
  `~/.claude.json` y `config.toml`, y enlaces de skills.
- Plan con operaciones `create`, `update`, `unchanged`, `remove` y `conflict`; detección
  de deriva y de archivos ajenos o enlazados.
- Aplicación atómica con respaldo, registro de propiedad (`state.json`) y restauración de
  valores anteriores; reversión que se niega si algo cambió después.
- Validación contra el sistema: carpetas de skills y requisitos de la delegación de
  Claude Code en Codex (CLI y plugin oficial).
- Subcomandos `detect`, `status`, `plan`, `apply`, `rollback` y `validate`, con `--json`
  y `--home`.

### Aplicación de escritorio

- Tauri 2 con React: Resumen, Configuración efectiva, Capa personal, Cambios e Inventario.
- Confirmación en línea para aplicar y revertir; temas claro y oscuro heredados de NearProd.

### Limitaciones conocidas

- Solo macOS y Linux; Windows con WSL2 queda especificado como trabajo futuro.
- Hooks y plugins se inventarían, pero aún no se escriben.
- Claude Code no documenta cómo desactivar toda la delegación; Reins lo informa como aviso.
- La verificación real de carga en cada cliente queda como `not_run`.
