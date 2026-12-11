# Shape · Camino A «Lienzo» para todo Reins

- **Fecha:** 2026-12-01
- **Operación:** `shape` (skill `ui-design`), con la puerta de `ui-slop-guard`.
- **Estado:** propuesta pendiente. No es el `DESIGN.md` raíz ni autoriza código por sí sola. El
  contrato que acompaña a este documento es
  [`2026-12-01-DESIGN-propuesto.md`](2026-12-01-DESIGN-propuesto.md); aquí van la estructura,
  los estados, el teclado, el inventario de componentes y los criterios de aceptación.
- **Dirección aprobada:** camino A, con las decisiones de la sección «Elección (2026-12-01)» de
  [`2026-12-01-explorar-rediseno-reins-r2.md`](2026-12-01-explorar-rediseno-reins-r2.md).
- **Referencia visual y de comportamiento:**
  [`2026-12-01-maqueta-rediseno-reins-r2-A.html`](2026-12-01-maqueta-rediseno-reins-r2-A.html)
  (CSS y JS). Las desviaciones intencionadas se listan en §9.

## 0. Evidencia y límites

| Fuente | Qué aporta a este documento |
|---|---|
| Maqueta A (`…-r2-A.html`, 1914 líneas, leída entera) | Marco, tamaños, tokens oscuros, motor del lienzo (vista, encaje, grupos, aristas, etiquetas), flujo del asistente, aplicar, cajón, reglas, lista, teclado y rama de movimiento reducido |
| `…-r2-caminos.md` §1 y camino A | Reglas de carga visual, vocabulario de estados, reglas del grafo, movimiento, tokens y textos |
| `…-r2.md` «Elección» | Decisiones del usuario (abrir en el lienzo, posiciones por perfil, reglas fijadas por la política, aristas `#4a4a4a`, encuadre centrado, sin icono de capas en Skills, sin «Trabajar») |
| `2026-12-01-maquetas-r2-revision.md` | Hallazgos M1, M2 y m1–m6 de A; ya corregidos en la maqueta, se convierten aquí en criterios |
| `app/src/App.tsx`, `components.tsx`, `pickers.tsx`, `views/*.tsx`, `styles/*.css`, `types.ts` | Vistas y comportamiento que hay que alojar; componentes reutilizables; tipos reales (`Status`, `Plan`, `Op`, `ProfileProposal.changes`, `EnvRequirement.used_by`) |
| `app/src-tauri/tauri.conf.json` | Ventana por defecto 1180 × 780, mínima 860 × 560; CSP `default-src 'self'` |
| `docs/spec/05`, `09`, `14`, `README.md` | Estados obligatorios, asistente actual (sin respuesta por partes), «Probar» por cliente completo (15–240 s), terminal |
| `DESIGN.md` vigente | Reglas que se conservan (un primario por región, deshabilitado con borde discontinuo, estados con forma y texto, monoespaciada solo para código) |

Límites: no se observó ningún render de la aplicación ni de la maqueta en esta operación; todo
sale de lectura de código y documentos. No se consultó documentación de WebKit ni de Tauri: el
soporte de §10 es conocimiento previo y queda **por verificar** en la aplicación empaquetada. Los
servidores MCP de estándares no respondían; Reins es personal y no adopta estándares
corporativos de marca, así que ninguna decisión depende de ellos.

## 1. Brief

- **Producto:** Reins, entorno de escritorio (Tauri 2, macOS y Linux) de código abierto para ver,
  entender y cambiar con un asistente los harnesses de Claude Code y Codex de una persona o un
  equipo (política corporativa + perfil personal).
- **Público:** el usuario y su equipo; personas técnicas que usan Claude Code o Codex.
- **Tarea principal:** entender cómo está montado el harness y cambiarlo, casi siempre pidiéndolo
  al asistente, sin que skills, hooks, plugins e instrucciones se pisen.
- **Pregunta de la pantalla de entrada:** «¿Cómo está montado mi harness?»
- **Restricciones:** una pregunta por pantalla; como mucho siete grupos de entrada; detalle a
  demanda; un panel a la vez; la interfaz nunca escribe configuración por su cuenta (vista previa
  y respaldo antes de escribir); honestidad de estados (declarado, instalado, verificado).

Clasificación del alcance:

| Qué | Decisión |
|---|---|
| Identidad visual (NearProd grafito y acero) | **Reemplazar** por la de A (`lunar-grey-bronze`, Mona Sans, Geist Mono), aprobada por el usuario |
| Navegación lateral agrupada | **Reemplazar** por lienzo + barra superior + «⋯» + hojas, aprobado |
| Comportamiento de las vistas existentes | **Conservar**: cada vista se aloja en el nuevo marco con su comportamiento actual (§2) |
| Mapa con React Flow | **Reemplazar** por el lienzo a medida (SVG + HTML) |
| Tema claro | **Crear** el equivalente del tema oscuro aprobado (contraste en `DESIGN` propuesto) |
| Componentes compartidos (`Badge`, `Alert`, `DiffView`, `Tabs`, `TextField`, `SelectField`, `Menu`, `Segmented`, `Resolved`, `CodeView`, `Markdown`, `Thumbnails`) | **Reutilizar** y extender lo justo (§7) |

## 2. Mapa de pantallas y navegación

Reins tiene **una sola pantalla de fondo, el Lienzo**. Todo lo demás entra encima y sale:

- **Paneles flotantes no modales** (como mucho uno abierto): Inspector, Asistente, Aplicar y el
  cajón de Archivos. Se abren desde el lienzo y dejan el grafo visible.
- **Hojas modales** (`<dialog>` con `showModal()`): alojan las vistas de gestión que hoy son
  páginas. Atenúan el lienzo, contienen el foco y lo devuelven al cerrar.
- **Menús y globos**: perfil, «⋯», «¿Qué se envía?», «Ver cuáles».
- **«Ir a…» (`⌘P`)**: buscador de piezas, hojas y acciones (§2.3; decisión pendiente de confirmar).

### 2.1 Dónde vive cada vista existente

| Vista actual (`app/src`) | Nuevo lugar | Cómo se llega | Presupuesto de carga de entrada |
|---|---|---|---|
| Vista general › Mapa (`Overview` + `HarnessMap`) | **Lienzo** (`Canvas`), pantalla de inicio | Arranque; `Esc` desde cualquier capa | 1 perfil · 2 filtro de cliente · 3 grafo · 4 barra del asistente · 5 «Aplicar n cambios» (solo con cambios guardados) · 6 zoom y «Ver como lista» · 7 «Avisos» (solo si hay errores, variables obligatorias que faltan o ningún cliente). Un marcador de excepción por nodo como mucho |
| Vista general › Detalle (`Effective`) | **Vista de lista** (`ListView`, `role="tree"`) y modo **Capas** | `L` (con el foco en el lienzo), «Ver como lista», «⋯ › Ver como lista»; `C` o «⋯ › Capas» | Árbol con nombre, tipo, relación en texto y solo los estados de excepción. Capas: una frase arriba («La política gana en n valores.») y la capa escrita bajo cada nodo |
| Vista general › Clientes y avisos (`Summary`, `Findings`) | Hoja **Clientes y avisos** (`HealthSheet`), pestaña «Avisos» y «Clientes» | Botón «Avisos» de la barra (si existe); «⋯ › Clientes y avisos»; `⌘P` | Pestaña Avisos: hallazgos de más a menos grave, cada uno con «Ver en el lienzo» si tiene pieza. Clientes: binario, versión, carpeta, «Volver a detectar» (primaria) |
| Inventario (`Inventory`) | Hoja **Clientes y avisos**, pestaña «Inventario» | Igual que la anterior | Lo instalado por cliente con propietario (Reins o ajeno); sin recuentos en los títulos |
| «Probar en los clientes» y «Abrir en la terminal» (`HarnessMap`) | Hoja **Clientes y avisos**, pestaña «Clientes»; «Probar» también en el **Inspector** | Inspector › «Probar»; `⌘P` › «Probar con Claude Code» / «Abrir Codex en la terminal» | Una primaria por cliente («Probar con …»); resultados por pieza como marcas en el lienzo |
| Perfiles (`Profiles`) y política corporativa | Menú de perfil (`ProfileSwitch`) para activar y cambiar de ámbito; hoja **Perfiles y política** (`ProfilesSheet`) para crear, duplicar, borrar, exportar e importar | Clic en «Personal ▾»; «Gestionar perfiles…» al final del menú; `⌘P` | Menú: perfiles (radio), separador, «Política del equipo · v1.2.0», separador, «Gestionar perfiles…». Hoja: la vista actual sin su `page-head` |
| Editor de perfil (`Editor`, 8 pestañas) | **Inspector › Editar** para los campos frecuentes de una pieza; hoja **Editor** (`EditorSheet`) para el resto | Inspector › «Editar» › «Más opciones»; menú de perfil › «Editar el perfil completo»; propuesta › «Ajustar en el editor» | Inspector: 2–4 campos y «Guardar en el perfil». Hoja: el `Editor` actual abierto en la pestaña de la pieza (`initialTab`) y con la pieza desplegada |
| Política (edición) | El mismo Lienzo en **ámbito Política** | Menú de perfil › «Política del equipo»; «⋯ › Política» | El lienzo no cambia de forma: lo que no es de la política queda oculto (fantasma) y el nombre del perfil pasa a «Política del equipo v1.2.0» |
| Historial de la política (`PolicyHistory`) y reversión de Cambios (`Changes`) | Hoja **Historial** (`HistorySheet`) con pestañas «Aplicaciones» y «Versiones de la política» | «⋯ › Historial»; enlace del pie de Aplicar («Puedes revertirlo en Historial») | Una lista por pestaña; «Revertir» o «Restaurar» con confirmación en línea |
| Biblioteca y cuarentena (`Library`) | Hoja **Biblioteca** (`LibrarySheet`) | «⋯ › Biblioteca · n en cuarentena»; Inspector de una pieza en cuarentena › «Revisar en Biblioteca»; `⌘P` | Cuarentena primero si tiene elementos (decisión pendiente); importar después |
| Variables (`Variables`) | Hoja **Variables** (`VariablesSheet`) | «⋯ › Variables · n faltan»; Inspector de una pieza con variable que falta › «Definir variable»; `⌘P` | La variable pedida aparece primero y enfocada |
| Cambios (`Changes`) | Panel **Aplicar** (`ApplyPanel`) | «Aplicar n cambios» en la barra superior; Asistente › «Revisar y aplicar» | Lista de archivos con su verbo, «Aplicar con respaldo» (primaria) y «Cancelar» |
| Adopción (`Adopt`) | Hoja **Adopción** (`AdoptSheet`) | Estado vacío › «Adoptar mi configuración actual» (primaria); «⋯ › Adopción» | La vista actual; al terminar, la hoja se cierra y los nodos entran por filas |
| Ajustes (`Settings`) | Hoja **Ajustes** (`SettingsSheet`) | «⋯ › Ajustes»; `⌘,` | Seguridad de importación (actual) + «Apariencia: Sistema · Claro · Oscuro» |
| Asistente (`AssistantPanel`, acoplado o en hoja) | **Barra del asistente** + **panel flotante** (560 × 520) | `⌘K`; clic en la barra; Inspector › «Pedir un cambio» (adjunta la pieza) | Ver §3.3 |
| Reglas del asistente (nuevo) | Hoja **Reglas del asistente** (`RulesSheet`) | Engranaje del panel del asistente; «⋯ › Reglas del asistente» | Cinco secciones planas de la maqueta + reglas fijadas por la política |
| Explorador de archivos (`FileBrowser`) | Cajón **Archivos** (`FilesDrawer`), 55 % del alto | Inspector › «Ver archivo» / «Ver archivos» / «Ver script»; propuesta › «Ver en archivos»; «⋯ › Archivos» | Lista de archivos a la izquierda; contenido con números de línea a la derecha; «Capas» y, con deriva, «Comparar» |

Las hojas alojan las vistas **con su comportamiento actual**. La hoja aporta el título y el botón
de cerrar; la vista pierde su `page-head` y su contenedor `.page`. Cada hoja queda pendiente de
una pasada de `distill` propia (por ejemplo, Biblioteca y Editor son densas): esa pasada no forma
parte de este shape y no debe quitar requisitos.

### 2.2 Menús

**Menú de perfil** (`ProfileSwitch`): cabecera «Perfiles» · un `menuitemradio` por perfil
(activar = `api.activateProfile`, como hoy) · separador · «Política del equipo · v1.2.0» (cambia
el ámbito a Política; no activa nada) · separador · «Editar el perfil completo» · «Gestionar
perfiles…». Sin perfiles: «Ninguno» marcado y «Crear un perfil…».

**Menú «⋯»** (`MoreMenu`, orden de la maqueta más lo que faltaba): Archivos · Política ·
Biblioteca (con «· n en cuarentena» si n > 0) · Variables (con «· n faltan» si n > 0) · Adopción ·
Historial · Reglas del asistente · Clientes y avisos · Ajustes · separador · Capas `C`
(casilla) · Ver como lista `L` · Ordenar `O`. El botón «⋯» no lleva recuento.

### 2.3 «Ir a…» (`⌘P`)

Hoja pequeña con un campo y resultados agrupados en «Piezas», «Pantallas» y «Acciones» (como
mucho 8 visibles). Sin texto, enseña las pantallas. Elegir una pieza la enfoca en el lienzo y
abre su Inspector; una pantalla abre su hoja; una acción se ejecuta (Probar con…, Abrir en la
terminal, Volver a detectar, Ordenar, Capas, Exportar el perfil…, Importar…). Se propone `⌘P`
porque `⌘K` ya es el asistente (aprobado) y el público conoce el «abrir rápido» de los editores.
Alternativa: integrar la búsqueda en la barra del asistente. **Decisión pendiente** (§11).

## 3. Pantallas clave del producto (más allá de la maqueta)

Las pantallas de la maqueta (inicio, inspección, asistente, propuesta, análisis, reglas, cajón,
política frente a perfil, aplicar y deriva) se implementan como en el HTML. Aquí se añaden las
reglas que la maqueta da por supuestas al pasar a datos reales.

### 3.1 Lienzo con datos reales

- **Modelo:** el grafo se deriva de `Status.effective` + `Plan` + resultados de «Probar» +
  conflictos (cuando existan en el núcleo). Un nodo por: Instrucciones (una sola pieza para
  `CLAUDE.md`/`AGENTS.md`), Agente principal, cada subagente, cada MCP, grupo Skills, grupo Hooks
  y cada plugin.
- **Disposición automática** (determinista, sin motor, como `docs/spec/14`): fila 1,
  Instrucciones; fila 2, Agente principal; fila 3, subagentes (como mucho 5 por fila; si hay más,
  otra fila debajo); columna izquierda, MCP (apilados cada 90 px); columna derecha, Skills, Hooks
  y plugins. Separaciones de la maqueta: 250 px entre subagentes, 140–170 px entre filas.
- **Agrupar para no saturar:** más de 8 subagentes se pliegan en «Subagentes · n»; más de 6 MCP,
  en «MCP · n»; más de 3 plugins, en «Plugins · n». Un grupo desplegado con 6 o más hijos muestra
  una lista dentro del nodo (máximo 8 filas con desplazamiento), no más nodos.
- **Skills de un subagente** (`docs/spec/14`): no se dibujan como nodos; el Inspector del
  subagente dice «Usa 2 skills: …». Es una desviación del mapa actual para mantener la carga baja.
- **Delegación desactivada:** la línea secundaria del Agente principal dice «Sin delegación» y no
  se dibujan sus aristas hacia los subagentes; el Inspector lo explica.
- **MCP desactivado:** nodo al 30 % con la línea «Desactivado».
- **Posiciones por perfil:** al soltar un nodo se guarda su posición (rejilla de 8 px) en
  `localStorage` con la clave `reins.layout.v1.<profileId>` (o `…policy` en ámbito Política),
  como las preferencias que ya guarda `App.tsx`. «Ordenar» (`O`) borra las posiciones del perfil
  y vuelve a la disposición automática. Una pieza nueva sin posición guardada toma la automática.
  Si el almacenamiento falla, las posiciones duran lo que la ventana.
- **Encuadre inicial:** centrado entre la barra superior y la del asistente, escala máxima 100 %,
  mínima 50 %.

### 3.2 Inspector con datos reales

Presupuesto: nombre, tipo y capa en la meta, una frase de qué hace, modelo por cliente y, si
existe, el marcador principal en una línea. **Acción primaria = la que resuelve el marcador más
grave**; si no hay marcador, «Pedir un cambio»:

| Marcador principal del nodo | Primaria del Inspector |
|---|---|
| Error de validación | «Ver el error» (abre Clientes y avisos en ese hallazgo) |
| Cambió fuera de Reins | «Comparar» (cajón en modo comparación) |
| Conflicto | «Resolver con el asistente» (abre el asistente con las dos piezas adjuntas) |
| Falta una variable | «Definir variable» (hoja Variables, enfocada) |
| No cargado | «Probar de nuevo» |
| En cuarentena | «Revisar en Biblioteca» |
| Plugin o hook ajeno | «Probar» (no hay edición) |
| Ninguno | «Pedir un cambio» |

Secundarias como enlaces: «Editar», «Ver archivo», «¿De dónde sale?» (reutiliza `Resolved` y
`ChainStep` de `pickers.tsx`), «Probar». «Probar» ejecuta `api.verifyProvider` en los clientes
donde se instala la pieza, uno tras otro, con tiempo transcurrido y «Cancelar»; el resultado
actualiza las marcas de **todas** las piezas, no solo la abierta (el núcleo prueba el cliente
completo, 15–240 s).

### 3.3 Asistente con el núcleo actual

- **Barra:** «Pide un cambio o pregunta…» y `⌘K`. Mientras trabaja: «**Esperando a Claude Code** ·
  14 s»; con propuesta sin guardar: «**Propuesta sin guardar** · ábrela para revisarla»; con error:
  «**El asistente no respondió** · ábrelo para reintentar».
- **Progreso honesto:** el núcleo de hoy no entrega pasos ni respuesta por partes
  (`docs/spec/09`). Hasta que emita eventos de progreso, el panel enseña una sola línea con el
  agente y el tiempo transcurrido, «Cancelar» y el límite de 120 s, **sin** lista de pasos ni
  destellos de lectura en el lienzo. Cuando el núcleo emita eventos (`assistant://step` con la
  pieza leída), se activan «Ver pasos» y el destello de lectura de la maqueta.
- **Propuesta:** explicación de 1–3 frases y una línea por elemento de
  `ProfileProposal.changes` (P1…Pn) con «Ver diferencia» (`DiffView`). Seguridad y conflictos
  solo aparecen cuando el núcleo los calcule (§8); sin ellos, la propuesta no inventa veredicto.
  Acciones: «Guardar en el perfil» (primaria; confirmación en línea «Reemplazar el perfil
  guardado», como hoy), «Ajustar en el editor» (abre `EditorSheet` con la propuesta como borrador:
  sustituye a «Aplicar al borrador»), «Ver en archivos» y «Descartar».
- **Pregunta sin cambios:** respuesta en texto (`Markdown`), sin acciones de propuesta.
- **Conversación por perfil**, imágenes (máx. 4), «Leer enlaces» e «Importar y adjuntar» de
  GitHub se conservan del panel actual; «Leer enlaces» pasa a ser una regla en `RulesSheet`
  («Qué puede hacer») con el mismo valor por defecto.
- **Ventana estrecha (< 1100 px):** la decisión que bloquea va primero (seguridad y conflictos) y
  los cambios se pliegan en «n cambios · Ver» (hallazgo M1).

### 3.4 Aplicar con el núcleo actual

- «Aplicar n cambios», donde n = operaciones del `Plan` distintas de `unchanged` (archivos). La
  meta del panel dice el perfil y los clientes, no repite el número.
- Filas: verbo («Crear», «Actualizar», «Quitar»), ruta en monoespaciada y, al pulsar, su
  diferencia. Las operaciones `conflict` se muestran con el rombo «Cambió fuera de Reins».
- **Errores de validación bloquean:** nota de error arriba («No se puede aplicar: 1 error de
  validación.») con los hallazgos (`Findings`) y «Ver en el lienzo»; «Aplicar con respaldo» queda
  deshabilitado (borde discontinuo) y descrito por esa nota.
- **Progreso:** si el núcleo solo devuelve el resultado final (`ApplyReport`), el pie dice
  «Aplicando n archivos… no cierres Reins.» con el tiempo transcurrido y las filas se actualizan
  al terminar. Los pasos por fila (Respaldo → Escritura → Verificación) de la maqueta requieren
  eventos del núcleo (§8).
- **Hecho:** «Aplicado. Respaldo guardado; puedes revertirlo en Historial.» y el momento de
  confirmación en los nodos afectados (DESIGN, movimiento).
- **Deriva:** el texto de error de la maqueta, «Comparar» (primaria) y «Sobrescribir de todos
  modos» (secundaria, con confirmación en línea).

## 4. Estados

Vocabulario de marcadores de nodo (forma + texto, nunca solo color). Se amplía el de la maqueta
con dos estados que el producto ya tiene datos para mostrar:

| Estado | Forma | Texto en el nodo | Color del texto | Prioridad (1 = gana) |
|---|---|---|---|---|
| Error de validación | círculo con aspa | «Error» | `err` | 1 |
| Cambió fuera de Reins | rombo | «Cambió fuera de Reins» | `warn` | 2 |
| Conflicto | triángulo | «Conflicto» | `warn` | 3 |
| Falta una variable (**nuevo**) | llave | «Falta GITHUB_TOKEN» | `warn` | 4 |
| No cargado | círculo hueco | «No cargado» | `warn` | 5 |
| En cuarentena | candado | «En cuarentena» | `muted` | 6 |
| Propuesta | borde discontinuo de acento | «Propuesta · P1» | `accent` | se suma al marcador |
| Ajeno | borde punteado, fondo transparente | «No gestionado» | `muted` | — |
| Al día / verificado | — | nada | — | solo en el Inspector |

Un nodo muestra **un** marcador (el de mayor prioridad); el Inspector y la lista los enumeran
todos. «Falta una variable» usa `EnvRequirement.used_by` para saber qué pieza la necesita; las
variables sin pieza cuentan en «Avisos».

Estados por superficie:

| Superficie | Estado | Comportamiento | Evidencia requerida |
|---|---|---|---|
| Lienzo | Carga inicial | Centro: «Leyendo tu configuración» y, tras 2 s, el tiempo transcurrido. Sin barra simulada ni lista de archivos inventada; sin animación en bucle | Render con `api.status` retrasado |
| Lienzo | Recarga | El grafo anterior sigue visible; ningún parpadeo | Render tras «Volver a detectar» |
| Lienzo | Error al leer | Centro: «No se pudo leer tu configuración: <error>» y «Reintentar» (primaria). Si había grafo, se mantiene y el error va en un aviso superior | Render con error simulado del núcleo |
| Lienzo | Primer uso (sin piezas) | Nodo fantasma «Agente principal · Sin piezas», texto de vacío de la maqueta, «Adoptar mi configuración actual» (primaria) y «Empezar con el asistente». Filtro y zoom ocultos | Render con perfil vacío |
| Lienzo | Sin clientes detectados | Aviso superior de una línea: «No se detecta Claude Code ni Codex. Puedes preparar tu perfil; aplicar necesita al menos uno.» con «Volver a detectar». «Avisos» visible. El asistente abre con «El asistente necesita Claude Code o Codex instalado.» y el campo deshabilitado | Render con detecciones vacías |
| Lienzo | Un solo cliente objetivo | El filtro de cliente desaparece (no hay nada que filtrar) | Render con `providers` de longitud 1 |
| Lienzo | Sin perfil activo | Menú de perfil con «Ninguno»; el lienzo muestra la política si existe y, si no, el primer uso | Render sin perfil |
| Lienzo | Deriva | Rombo en los nodos cuyo archivo nativo cambió; la aplicación se detiene en el error de deriva | Render con `Op.op = "conflict"` |
| Lienzo | Cuarentena | Candado en la pieza propuesta o adjunta; el menú «⋯» dice «Biblioteca · n en cuarentena» | Render con `library.quarantine > 0` |
| Lienzo | Variables que faltan | Llave en la pieza que la usa; «⋯ › Variables · n faltan»; «Avisos» si alguna es obligatoria | Render con `env.missing` |
| Lienzo | Filtro de cliente | Lo que no se instala en ese cliente baja al 30 % y no desaparece | Captura con «Codex» |
| Lienzo | Ámbito Política | Lo que no es de la política queda fantasma (oculto sin mover el resto); la barra del asistente dice «Pide un cambio en la política…» | Captura |
| Inspector | Edición | Formulario corto; «Guardar en el perfil» (primaria) y «Cancelar»; error de validación bajo el campo (`TextField` con `error`) | Interacción |
| Inspector | Probar en curso / hecho / fallo | Línea con tiempo y «Cancelar»; resultado «Verificado: Claude Code lo ve.» o «No cargado: …» | Interacción con cliente real |
| Asistente | Primer uso | Aviso de una vez («El asistente envía tu perfil (sin secretos)…») con «Entendido» | Render |
| Asistente | Trabajando / cancelado / sin respuesta (120 s) / propuesta / guardada / descartada / respuesta sin cambios / sin agente | Textos de la maqueta (§A.6 de `-caminos.md`) y §3.3 | Recorrido |
| Aplicar | Inactivo / aplicando / hecho / deriva / bloqueado por validación / error genérico | §3.4. Error genérico: «No se aplicó: <error>. No se escribió nada.» si el núcleo lo garantiza; si no, el texto del núcleo | Recorrido |
| Archivos | Sin archivo / binario / demasiado grande / carpeta | Comportamiento actual de `FileBrowser` | Render |
| Hojas | Carga / vacío / error de cada vista | Los estados actuales de cada vista (todas tienen `Busy`, `Empty` y `Alert`) | Render por hoja |

## 5. Teclado

| Atajo | Dónde | Acción |
|---|---|---|
| `⌘K` | Global | Abrir o cerrar el asistente (sustituye a `⌘J`) |
| `⌘P` | Global | «Ir a…» (pendiente de confirmar) |
| `⌘,` | Global | Ajustes |
| `Esc` | Global | Cierra, en orden: menú o globo → hoja → panel → selección → lista → Capas |
| `Tab` | Barra superior → lienzo | Entra en el lienzo por el Agente principal (tabindex itinerante) |
| Flechas | Nodo enfocado | Ir al nodo vecino por posición |
| `⌥` + flechas | Nodo enfocado | Mover el nodo 8 px (y guardar la posición) |
| `Intro` / `Espacio` | Nodo enfocado | Inspeccionar; en un grupo, desplegar y abrir su Inspector |
| `C` · `L` · `O` | **Solo con el foco en el lienzo o en la lista** | Capas · Ver como lista / como lienzo · Ordenar |
| `⌘+` · `⌘−` · `⌘0` | Lienzo | Acercar · alejar · encajar todo (50–200 %) |
| `Espacio` + arrastrar | Lienzo | Desplazar |
| Flechas, `→`/`←`, `Intro` | Lista (`role="tree"`) | Recorrer, desplegar/plegar, inspeccionar |
| `Intro` / `⇧Intro` | Campo del asistente | Enviar / nueva línea |
| Flechas, `Intro`, `Esc` | Menús | Recorrer, elegir, cerrar y devolver el foco al botón |

Las teclas de una letra quedan limitadas al lienzo y la lista para cumplir WCAG 2.2 2.1.4 (en la
maqueta eran globales). `⌘K`, `⌘P` y `⌘,` deben comprobarse frente al menú nativo de Tauri en
macOS.

## 6. Accesibilidad

Objetivo: WCAG 2.2 AA en lo aplicable a una aplicación de escritorio. No es una certificación.

- **Nodos:** elementos `<button>` reales posicionados (no `div role="button"`), con nombre
  accesible «nombre, tipo, estados de excepción, plegado/desplegado, no se instala en este
  cliente». Tabindex itinerante: solo un nodo con `tabindex=0`.
- **Lienzo:** `<main aria-label="Estructura del harness">` con una descripción oculta de los
  atajos (`aria-describedby`). Las aristas son `aria-hidden`; la relación está en el texto de la
  lista y del Inspector. Las etiquetas de conflicto son botones enfocables.
- **Alternativa equivalente:** la vista de lista contiene todos los nodos visibles, sus relaciones
  en texto y los mismos estados. «Ver como lista» siempre está a un clic.
- **Paneles no modales:** al abrir, el foco va al título (`tabindex=-1`); `Esc` cierra y devuelve
  el foco al elemento que lo abrió. Solo un panel a la vez.
- **Hojas modales:** `<dialog>.showModal()` (foco contenido y fondo inerte nativos), título con
  `aria-labelledby`, devolución del foco al cerrar.
- **Anuncios (`role="status"`, cortés):** propuesta lista («Propuesta lista: 3 cambios.»), guardado,
  aplicado, cancelado, resultado de «Probar». Errores con `role="alert"`.
- **Estados:** siempre forma + texto (§4). El color de la capa nunca se usa solo.
- **Contraste y objetivos:** valores en el `DESIGN` propuesto; objetivos de al menos 24 × 24 px
  (la «×» de las fichas adjuntas pasa de 22 a 24).
- **Movimiento:** `prefers-reduced-motion` respetado en CSS y en JS, incluso si cambia durante una
  animación.
- **Zoom del sistema y texto largo:** nombres de nodo con elipsis y nombre completo en el nombre
  accesible y en el Inspector; rutas con `overflow-wrap:anywhere` en paneles.

## 7. Inventario de componentes

Orden aplicado: reutilizar → componer → extender → crear. Las rutas son de `app/src`. Las props
son orientativas (TypeScript); los nombres de componentes y props van en inglés.

### 7.1 Marco

| Componente | Propósito | Props esperadas | Estados y variantes | Reutiliza / sustituye |
|---|---|---|---|---|
| `AppFrame` | Raíz: barra superior, lienzo, capa de paneles y hojas; dueño del estado de interfaz | `status`, `plan`, `profiles`, `onRefresh` | `panel: "inspector" \| "assistant" \| "apply" \| "files" \| null`; `sheet: SheetId \| null`; `scope: "profile" \| "policy"` | Sustituye el JSX de `App.tsx` (barra, `sidebar`, `main`, acoplado del asistente). Conserva `refresh`, `pref`/`savePref`, `activate`, `ViewBoundary` |
| `TopBar` | Barra de 48 px fundida con el lienzo | `left`, `center`, `right` (slots) | Normal; vacío/carga (filtro y zoom ocultos) | Sustituye `.topbar` |
| `ProfileSwitch` | Activar perfil, cambiar de ámbito y gestionar | `profiles`, `activeId`, `scope`, `policy: {name, version} \| null`, `onActivate`, `onScope`, `onManage`, `onEditFull` | Perfil; Política (con versión); sin perfil | Sustituye el `select` de la barra; usa `Menu` extendido |
| `ClientFilter` | Filtro «Ambos · Claude Code · Codex» | `value`, `onChange`, `available: Provider[]` | Oculto con un solo cliente; cliente no detectado deshabilitado con texto | Reutiliza `Segmented` (`pickers.tsx`) con etiqueta visualmente oculta y variante `toolbar` |
| `AttentionButton` | Lleva a «Clientes y avisos» | `errors`, `warnings`, `missingRequired`, `noClients`, `onOpen` | Oculto si todo es 0; < 960 px solo icono + número con `aria-label` | Sustituye el botón de avisos de `App.tsx` |
| `ApplyButton` | Primario «Aplicar n cambios» | `count`, `onOpen` | Oculto si `count = 0` o en ámbito Política | Sustituye «Aplicar cambios (n)» |
| `MoreMenu` | Menú «⋯» | `quarantine`, `missingEnv`, `layers`, `onAction(id)` | Casilla de Capas marcada | Usa `Menu` extendido |
| `Menu` (extender) | Menú accesible | Añadir: `items` con `kind: "item" \| "radio" \| "checkbox" \| "separator" \| "heading"`, `checked`, `shortcut`, `placement: "down" \| "up"`, `align: "start" \| "end"` | Flechas, `Intro`, `Esc` con devolución del foco, cierre al pulsar fuera | Extiende `Menu` de `pickers.tsx` (hoy sin flechas ni separadores) |
| `Popover` | Globos «¿Qué se envía?» y «Ver cuáles» | `anchor`, `label`, `children`, `onClose` | Arriba/abajo | Nuevo (pequeño); mismo posicionamiento que `Menu` |
| `Toast` | Confirmación breve | `message` | Visible 2,6 s; `role="status"` | Nuevo |
| `Icon` | Glifos del vocabulario de estados y controles | `name`, `size: 12 \| 14 \| 16` | `tri`, `rhomb`, `ring`, `lock`, `key`, `error`, `check`, `x`, `chev`, `dots`, `gear` | Nuevo sprite SVG inline (sin librería, se conserva D4) |
| `StateMark` | Marcador de estado con forma y texto | `state`, `label?`, `compact?` | Los de §4 | Nuevo; se usa en nodo, lista, Inspector y filas de Aplicar. Convive con `Badge` en las hojas |
| `Kbd` | Tecla | `children` | — | Estilo `kbd` existente |

### 7.2 Lienzo

| Componente | Propósito | Props esperadas | Estados y variantes | Reutiliza / sustituye |
|---|---|---|---|---|
| `Canvas` | Vista desplazable y ampliable con rejilla de puntos | `model: GraphModel`, `positions`, `view`, `region` (zona libre de paneles), `selectedId`, `hotId`, `filter`, `scope`, `layers`, `onSelect`, `onMove`, `onViewChange` | normal · vacío · carga · error; `focusing` (aristas ajenas al 30 %) | Sustituye `HarnessMap` (React Flow) y la pestaña Mapa de `Overview` |
| `useGraphModel` | Deriva nodos y aristas de los datos reales | `status`, `plan`, `verify`, `conflicts?`, `proposal?` → `GraphModel` | Agrupa según §3.1 | Nuevo; reemplaza la construcción de nodos de `HarnessMap` |
| `useCanvasLayout` | Disposición automática + posiciones por perfil | `model`, `profileKey` → `positions`, `move(id, x, y)`, `reset()`, `dirty` | Ajuste a 8 px; persistencia en `localStorage` | Nuevo |
| `useCanvasView` | Encaje, zoom, desplazamiento y «que se vea» | `region`, `positions` → `fitTo(ids, extra?)`, `fitAvoid(ids)`, `ensureVisible(ids)`, `zoomBy(f, cx?, cy?)` | Escala 0,5–2 | Nuevo; porta `fitTo`, `fitAvoid`, `ensureVisible` de la maqueta |
| `GraphNode` | Pieza del harness | `node: GraphNodeData` (`id`, `kind`, `name`, `subline`, `layer`, `clients`, `marks`, `proposal?`, `parent?`, `children?`, `disabled?`), `selected`, `dimmed`, `ghost`, `layers`, `onActivate` | Tamaños por `kind` (principal 232 × 68, instrucciones 200 × 52, subagente 184 × 56, MCP/grupo/plugin 168 × 52, hijo 148 × 44); seleccionado (anillo de acento); propuesta (discontinuo); ajeno (punteado); atenuado; fantasma; Capas (relleno por capa, mitades del principal); grupo plegado/desplegado/lista | Nuevo, `<button>`. Contiene un `<span class="ring">` para destellos (no `::after`) |
| `GraphEdge` | Arista Bézier con zona de puntero ancha | `edge` (`id`, `from`, `to`, `kind: "base" \| "child" \| "conflict"`, `route?: "curve" \| "bracket"`), `hot`, `dim` | Reposo `edge`; activa `edge-hot`; conflicto discontinuo `warn`; entrada trazada | Nuevo; porta `geom()` de la maqueta |
| `EdgeLabel` | Etiqueta de arista a demanda | `text`, `lead?`, `x`, `y`, `visible` | Corta (píldora) o larga (radio 10); oculta al arrastrar o si la arista es corta | Nuevo |
| `ConflictLabel` | Etiqueta de conflicto siempre visible, enfocable | `conflictId`, `title`, `resolution?`, `x`, `y`, `side: "center" \| "left"`, `onOpen` | Con o sin resolución («P2 lo resuelve» / «Sin resolver») | Nuevo, `<button>` |
| `ZoomControls` | −, porcentaje (encajar), + · «Ver como lista» · «Ordenar» | `scale`, `onZoom`, `onFit`, `listMode`, `onToggleList`, `dirty`, `onOrder` | «Ordenar» solo si `dirty`; ocultos con asistente o cajón abiertos | Nuevo |
| `LayersBar` | Modo Capas: una frase arriba | `overrides: Override[]`, `onWhich`, `onClose` | Visible solo con Capas en ámbito Perfil | Nuevo; usa los datos de `Effective.overrides` |
| `ListView` | Alternativa accesible en árbol | `model`, `onInspect` | Grupos desplegados por defecto; estados de excepción en texto | Sustituye `Effective` (pestaña Detalle) |
| `CenterState` | Vacío, carga y error del lienzo | `kind`, `message`, `actions` | §4 | Nuevo; sustituye `Busy` en el lienzo |

### 7.3 Paneles

| Componente | Propósito | Props esperadas | Estados y variantes | Reutiliza / sustituye |
|---|---|---|---|---|
| `FloatingPanel` | Base de los paneles no modales | `kind: "side" \| "assistant" \| "drawer"`, `open`, `label`, `onClose`, `initialFocusRef` | Lateral 400 px; asistente 560 × 520; cajón 55 % del alto. < 1100 px: hoja inferior a todo el ancho | Nuevo |
| `Inspector` | Ficha de una pieza o de un conflicto | `target: {type: "node", id} \| {type: "conflict", id}`, `model`, `scope`, `onAsk`, `onEdit`, `onOpenFile`, `onProbe` | Por tipo: principal, subagente, MCP, skill, hook, plugin, instrucciones, grupo, conflicto; modo edición | Nuevo. Usa `Resolved`/`ChainStep` (`pickers.tsx`), `DiffView`, `TextField`, `SelectField`, `ModelPicker`, `EffortPicker` |
| `OriginChain` | «¿De dónde sale?» | `chain: ChainStep[]` | Plegado/desplegado | Compone `Resolved` de `pickers.tsx` |
| `ProbeStatus` | Progreso y resultado de «Probar» | `state`, `startedAt`, `result?`, `onCancel` | en curso · verificado · no cargado · manual · ajeno · error | Nuevo; reutiliza los resultados de `api.verifyProvider` que hoy pinta `HarnessMap` |
| `AssistantBar` | Entrada flotante al asistente | `phase`, `scope`, `agentName`, `onOpen` | Reposo · trabajando · propuesta sin guardar · error; < 1100 px botón «Asistente ⌘K» | Sustituye el botón «Asistente ⌘J» de la barra |
| `AssistantPanel` (refactor) | Conversación, propuesta y reglas | `open`, `scope`, `targetId`, `agents`, `attach`, `onClose`, `onSaved`, `onOpenFiles`, `onOpenRules`, `onAdjustInEditor` | Fases de §4 | Refactoriza `views/AssistantPanel.tsx` (hilos por perfil, imágenes, enlaces, importación, confirmación). Quita `pinned`, `canPin`, `overlay` |
| `Composer` | Campo de petición con adjuntos | `value`, `onChange`, `onSubmit`, `chips`, `images`, `disabled`, `placeholder` | Vacío; con fichas; deshabilitado (sin agente) | Extrae el campo de `AssistantPanel`; reutiliza `Thumbnails`, `imagesFromPaste`, `pickImages`, `useImageDrop` (`attachments.tsx`) |
| `RunProgress` | Progreso del asistente | `agentName`, `startedAt`, `steps?`, `onCancel` | Sin pasos (núcleo actual) · con pasos (cuando existan) | Nuevo |
| `ProposalCard` | Propuesta P1…Pn | `proposal: ProfileProposal`, `security?`, `conflicts?`, `narrow`, `onSave`, `onAdjust`, `onFiles`, `onDiscard` | Sin decidir · bloqueada por seguridad (`DecisionPrompt`) · guardada · descartada | Extrae la tarjeta de `AssistantPanel`; reutiliza `DiffView` |
| `DecisionPrompt` | Una pregunta pegada al botón que bloquea | `question`, `primaryOption`, `onChoose`, `onMore` | — | Nuevo |
| `SecurityReport` | Análisis de seguridad plegado | `findings: ScanFinding[]`, `review?: AgentReview`, `decision`, `onDecide` | Tres bloques plegados y tres salidas | Compone el pintado de hallazgos de `Library.tsx` (`severityLabel`, `severityTone`) |
| `ConflictList` | Conflictos en una línea cada uno | `conflicts`, `onOpen`, `onHover` | Resuelto por Pn · sin resolver | Nuevo |
| `ApplyPanel` | Revisar y aplicar | `plan`, `onApply`, `onCompare`, `onOverwrite`, `onClose` | §3.4 | Sustituye `Changes` (la reversión pasa a `HistorySheet`); reutiliza `DiffView`, `Findings`, `count` |
| `ApplyRow` | Fila de archivo | `op: Op`, `status?`, `open`, `onToggle` | Verbo + ruta; con diferencia; marca de estado | Nuevo |
| `FilesDrawer` | Cajón de archivos | `mode: "files" \| "skill" \| "script"`, `files`, `current`, `pending?`, `layers`, `compare`, `onClose` | Vista previa de propuesta (diferencia); Capas; comparación con disco | Compone `FileBrowser` (árbol y vista previa), `CodeView` y `Markdown` (`markdown.tsx`), `DiffView` |
| `CodeView` (extender) | Código con números de línea y capas | Añadir `lineMeta?: {layer?, flag?}[]` y `layers: boolean` | Margen de 4 px por capa + nombre al pasar el puntero o con Capas | Extiende `CodeView` de `markdown.tsx` |

### 7.4 Hojas

| Componente | Propósito | Props esperadas | Estados y variantes | Reutiliza / sustituye |
|---|---|---|---|---|
| `Sheet` | Base modal (`<dialog>`) | `open`, `title`, `meta?`, `size: "form" \| "list" \| "editor"`, `footer?`, `onClose` | 640 / 880 / 960 px de ancho, alto máx. 86 %; < 1100 px: ancho `100vw − 32px` | Nuevo; cierre animado por JS (§10) |
| `RulesSheet` | Reglas del asistente | `rules`, `policyRules`, `scope`, `onSave` | Interruptor; fijada por la política (candado + «Fijada por la política», deshabilitado); garantía de Reins (candado + «Garantía de Reins») | Nuevo; reutiliza `TextField` (multilínea) y `Segmented` (agente) |
| `ProfilesSheet` | Perfiles y política | `onChanged`, `onEdit` | Los de `Profiles` | Aloja `views/Profiles.tsx` (incluye `PolicyHistory`) |
| `EditorSheet` | Editor completo | `profileId`, `tab`, `focusItem?`, `incoming?` | Los de `Editor` | Aloja `views/Editor.tsx`; añadir prop `focusItem` para desplegar la pieza |
| `LibrarySheet` | Biblioteca y cuarentena | `attachTo?` | Los de `Library` | Aloja `views/Library.tsx` |
| `VariablesSheet` | Variables | `focusName?` | Los de `Variables` | Aloja `views/Variables.tsx`; añadir `focusName` |
| `AdoptSheet` | Adopción | `onDone` | Los de `Adopt` | Aloja `views/Adopt.tsx` |
| `HistorySheet` | Aplicaciones y versiones | `revision`, `onChanged` | Pestañas | Aloja `PolicyHistory` y la reversión de `Changes`; usa `Tabs` |
| `HealthSheet` | Clientes y avisos | `status`, `tab`, `onRefresh` | Avisos · Clientes · Inventario | Aloja `Summary`, `Findings`, `Inventory` y «Probar»/«Abrir en la terminal» de `HarnessMap`; usa `Tabs` |
| `SettingsSheet` | Ajustes | `agents` | Seguridad + Apariencia | Aloja `views/Settings.tsx`; añade `Segmented` «Sistema · Claro · Oscuro» |
| `CommandMenu` | «Ir a…» | `items`, `onPick` | Vacío; sin resultados («Nada coincide con “…”.») | Nuevo |

Se retiran al terminar: `HarnessMap.tsx`, `Overview.tsx`, `Effective.tsx` (sustituida por
`ListView`), el CSS de `.sidebar`, `.nav-*`, `.page-head`, `.body.docked` y la dependencia
`@xyflow/react`. `Summary.tsx` y `Inventory.tsx` siguen dentro de `HealthSheet`.

## 8. Huecos del núcleo (especificar en `docs/spec/` antes de construir)

Según `AGENTS.md` («la especificación precede al código»). Mientras no existan, la interfaz no los
simula:

| Hueco | Qué falta | Qué muestra la interfaz mientras tanto |
|---|---|---|
| Conflictos | Función del núcleo que compare descripciones, hooks por `event` + `matcher` (propios y ajenos) e instrucciones de política frente a perfil | Sin marcas de conflicto ni aristas de conflicto |
| Reglas del asistente | Guardar reglas personales y **reglas fijadas por la política no anulables** (decisión del usuario); añadirlas al prompt | `RulesSheet` con lo que ya existe («Leer enlaces», agente) y las garantías fijas |
| Seguridad de una propuesta | Pasar lo que añade la propuesta por la validación de la biblioteca | Sin veredicto de seguridad en la propuesta; la cuarentena de la importación sigue igual |
| Progreso del asistente | Eventos de paso con la pieza leída | Solo tiempo transcurrido y «Cancelar» |
| Progreso de aplicar | Eventos por archivo (respaldo, escritura, verificación) | «Aplicando n archivos…» y resultado al final |
| Deriva por pieza | Relación archivo nativo → pieza | Rombo solo en Aplicar (filas `conflict`) |
| Posiciones del grafo | No es del núcleo: estado de interfaz en `localStorage` (§3.1). Documentarlo en `docs/spec/05` | — |

## 9. Desviaciones intencionadas respecto a la maqueta

1. Teclas `C`, `L` y `O` solo con el foco en el lienzo o la lista (WCAG 2.1.4).
2. Pasos del asistente, destellos de lectura y pasos por archivo solo con eventos reales del
   núcleo (honestidad de estados, `docs/spec/05`).
3. Borde de campos de formulario `#707070` (oscuro) en lugar de `#3a3a3a`, para 3:1.
4. Números de línea en `muted` (`#8f8f8f`, 4,4–5,8:1) en lugar de `#7a7a7a`.
5. «×» de las fichas adjuntas de 22 a 24 px.
6. Primario deshabilitado con borde discontinuo y sin relleno (regla vigente del `DESIGN.md`) en
   lugar de opacidad 0,45.
7. Destellos y relevo con un `<span>` hijo en lugar de `::after` + `pseudoElement` de la Web
   Animations API.
8. Cierre de las hojas animado por JS en lugar de `overlay`/`display allow-discrete`.
9. Nodos como `<button>` en lugar de `div role="button"`.
10. «Ir a…» (`⌘P`) y «Avisos» no estaban en la maqueta.
11. «Aplicar n cambios» cuenta archivos del plan (dato real), no elementos de la propuesta.
12. Sin indicador giratorio en bucle: tiempo transcurrido en texto.

## 10. Riesgos de implementación (WebKit y Tauri)

Todo **por verificar** en la aplicación empaquetada en macOS (WKWebView del sistema, ligado a la
versión de Safari instalada) y en Linux (WebKitGTK de la distribución).

| Tema | Riesgo | Propuesta |
|---|---|---|
| View Transitions | No todas las versiones de WebKit (sobre todo WebKitGTK) la tienen | No usarla en esta versión: la maqueta A no la necesita. Transiciones con CSS y Web Animations API |
| `@starting-style` y `transition-behavior: allow-discrete` | Recientes en Safari; `overlay` no está en WebKit | Entrada de hojas con `@starting-style` (si falta, aparecen sin animación); salida con WAAPI y `dialog.close()` al terminar |
| WAAPI con `pseudoElement` | Soporte desigual | Animar un elemento hijo real (`.ring`) |
| Pellizco en el trackpad | WebKit emite `gesturestart/gesturechange` (no `wheel` con `ctrlKey` como Chromium) y WKWebView puede ampliar la página | Escuchar `wheel` con `ctrlKey`/`metaKey` **y** `gesturechange` (`event.scale`); `preventDefault` en `gesturestart`; comprobar que el zoom de Tauri está desactivado |
| Rendimiento al arrastrar | Re-renderizar React en cada `pointermove` con 30–60 nodos | Posiciones en una referencia mutable; durante el arrastre, escribir `style.translate` del nodo y `d` de sus aristas en `requestAnimationFrame`; pasar a estado de React al soltar |
| Fuentes locales | CSP `default-src 'self'` | `@font-face` con archivos empaquetados por Vite (mismo origen); sin CDN |
| `font-stretch` con eje `wdth` | Depende del archivo variable | Comprobar el eje en el archivo elegido; si falta, elipsis sin estrechar |
| Atajos | `⌘K`, `⌘P`, `⌘,`, `⌘+/−/0` frente al menú nativo de Tauri | Probar en macOS; reasignar si el menú los captura |
| `prefers-reduced-motion` y `prefers-color-scheme` | Deben reflejar los ajustes de macOS en WKWebView | Comprobar con «Reducir movimiento» y apariencia del sistema |
| Escala de las etiquetas con zoom | `scale: var(--inv)` (propiedad individual) | Soportada en WebKit actual; si falla, aplicar `transform` |

## 11. Decisiones abiertas

| Decisión | Recomendación | Alternativa |
|---|---|---|
| «Ir a…» | `⌘P`, separado del asistente (`⌘K`) | Búsqueda de piezas dentro de la barra del asistente |
| Tema por defecto | Seguir al sistema; el oscuro es el de referencia; «Sistema · Claro · Oscuro» en Ajustes | Oscuro siempre por defecto |
| Barra de título | Nativa (sin cambios en `tauri.conf.json`) | Superpuesta (`titleBarStyle: "Overlay"`) con la barra superior como zona de arrastre: más limpia, más trabajo |
| Pasadas de `distill` por hoja | Después de alojar las vistas | — |

## 12. Criterios de aceptación para el browser-tester

Tamaños de ventana declarados por el producto (sustituyen a los de `visual-acceptance.md`,
porque la ventana mínima es 860 × 560): **1440 × 900, 1180 × 780 (por defecto), 1024 × 768 y
860 × 560**. Ambos temas. Con datos de ejemplo cargados por el principal (marcados como tales).
Nada de esto se ha ejecutado.

| Id | Criterio | Cómo se comprueba |
|---|---|---|
| `overflow` | Sin desplazamiento horizontal del documento; paneles, cajón y hojas dentro de la ventana en los cuatro tamaños | `scrollWidth <= clientWidth`; cajas de `.panel` y `dialog` dentro del viewport |
| `collide` | En el encuadre inicial ningún nodo se solapa con otro, con la barra del asistente ni con el zoom; ninguna etiqueta de conflicto tapa un nodo; al arrastrar no queda ninguna etiqueta de arista visible (m1) | Cajas de `.node`, `.clabel`, `.abar`, `.zoom`; captura por tamaño |
| `empty-visual` | El lienzo nunca queda en blanco: carga, vacío y error tienen texto y, si procede, acción | Captura de cada estado |
| `target-size` | Todo control ≥ 24 × 24 px a 860 × 560 | Medida de botones, fichas, conmutadores (o su etiqueta) |
| `contrast` | Texto ≥ 4,5:1 e iconos/bordes de control ≥ 3:1 en ambos temas con los pares del `DESIGN` propuesto. Excepciones registradas: E1 aristas en reposo, E2 borde de nodo | Colores computados |
| `focus` | Orden: perfil → filtro → avisos → aplicar → «⋯» → Agente principal → zoom → lista → barra del asistente. Foco visible (anillo de 2 px de acento con 2 px de separación) en todo. Al cerrar un panel, el foco vuelve al origen | Recorrido con `Tab` y capturas |
| `reduced-motion` | Con la preferencia emulada: paneles, cajón y hojas aparecen sin desplazamiento; la propuesta se dibuja de golpe; sin relevo de éxito; destello sustituido por «leído» fijo (cuando existan pasos) | Emulación y captura |
| `copy-tells` | Títulos, vacíos y errores coinciden con el microcopy aprobado; sin señales de `voice.md` | Lectura del texto renderizado |
| `real-content` | Fuera del modo de ejemplo, ninguna cifra, nombre o paso inventado; el progreso solo muestra lo que el núcleo informa | Revisión con un perfil real |
| `reins-load-budget` | Lienzo de inicio: ≤ 7 grupos y como mucho un primario; sin etiquetas de arista en reposo salvo las de conflicto; ≤ 1 marcador por nodo | Captura de inicio y conteo |
| `reins-one-panel` | Nunca hay dos de Inspector, Asistente, Aplicar o Archivos abiertos a la vez | Abrir cada uno desde otro |
| `reins-fit` | Encuadre inicial: diferencia entre el hueco superior (barra → primer nodo) y el inferior (último nodo → barra del asistente) ≤ 16 px; ningún nodo cortado por el borde (m2, m5) | Medida a 1440 × 900 y 1180 × 780 |
| `reins-positions` | Mover un nodo, cambiar de perfil y volver: la posición se conserva; «Ordenar» la restablece; ajuste a 8 px | Interacción |
| `reins-keyboard` | Flechas recorren vecinos; `⌥` + flechas mueve 8 px; `Intro` inspecciona; `Esc` cierra en el orden de §5; `C`/`L`/`O` no actúan con el foco en un campo ni fuera del lienzo | Interacción |
| `reins-list-parity` | La lista contiene los mismos nodos visibles y los mismos estados de excepción que el lienzo | Comparar `role="treeitem"` con `.node` visibles |
| `reins-narrow` | A 1024 × 768 y 860 × 560 la propuesta enseña la decisión que bloquea sin desplazarse (M1); la barra del asistente es el botón «Asistente ⌘K» | Captura de la propuesta |
| `reins-theme` | «Sistema · Claro · Oscuro» cambia el tema sin recargar; todos los estados de §4 se ven en ambos | Capturas por tema |
| `reins-disabled` | El primario deshabilitado tiene borde discontinuo, sin relleno, y `aria-describedby` hacia el motivo | Inspección de estilos |

Excepciones (formato de `visual-acceptance.md`):

- **E1 · `contrast` · aristas en reposo** (`#4a4a4a` sobre `#111111`, 2,13:1; claro `#a8a8a6` sobre
  `#f5f5f4`, 2,18:1). Aprobadas por el usuario para un lienzo tranquilo; la relación está en
  texto en la lista y el Inspector, y al pasar el puntero o el foco la arista pasa a `edge-hot`
  (6,7:1 y 5,9:1).
- **E2 · `contrast` · borde de nodo** (`#2b2b2b`, 1,33:1; claro `#d9d9d7`, 1,30:1). El nodo se
  identifica por su texto (WCAG 1.4.11 no exige el contorno de un componente con etiqueta); el
  foco y la selección usan el anillo de acento (≥ 3:1).
