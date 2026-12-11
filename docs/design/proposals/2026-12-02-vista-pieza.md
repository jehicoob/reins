# Shape · Vista dedicada por pieza

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

> Propuesta pendiente de aprobación (operación `shape` de `ui-design`). No modifica
> `DESIGN.md` ni el código. Cuando se apruebe, el principal publica el delta de §14 en
> `DESIGN.md` y actualiza `docs/spec/16-lienzo.md` (y la spec del Editor) antes de construir.
>
> Maqueta estática: [`2026-12-02-vista-pieza.html`](2026-12-02-vista-pieza.html) (enlaza los
> `tokens.css` y `lienzo.css` reales y añade solo las clases nuevas). Capturas:
> `2026-12-02-vista-pieza-panel-1440.png`, `-full-1440.png`, `-narrow-1024.png`,
> `-readonly-1180.png` y `-conflict-1440.png`. Datos de ejemplo.

## 0. Evidencia y límites

- **Autoridad:** `DESIGN.md` (`lienzo-1`, aprobado). Todo color, radio, tipografía, sombra y
  duración sale de sus tokens (`app/src/styles/tokens.css`) y de las clases `lz-*` de
  `app/src/styles/lienzo.css`. No se proponen colores, fuentes ni familias nuevas.
- **Código leído:** `app/src/App.tsx` (paneles, `region()`, `select`, teclado, menús),
  `app/src/lienzo/Inspector.tsx`, `app/src/views/Editor.tsx` (`AgentForm`, `AgentSummary`,
  `save`, `GeneralTab`, `DelegationSection`, `McpForm`, `HookForm`, `SkillsTab`),
  `app/src/lienzo/FilesDrawer.tsx`, `Code.tsx`, `Sheet.tsx`, `Assistant.tsx` (`ConnectCard`,
  `ProposalCard`), `Icon.tsx`, `Menus.tsx`, `app/src/components.tsx` (`Tabs`, `TextField`),
  `app/src/api.ts`, `core/src/profile.rs` (`save`, `save_policy`), `core/src/compose.rs`
  (`decompose`), `core/src/actions.rs` (respaldo del asistente).
- **Specs:** `docs/spec/16-lienzo.md`, `19-perfiles-modulares.md` («Almacenamiento», «Piezas»,
  «Lienzo de composición», «Cuándo pregunta y cuándo no», «Piezas en las dos capas»,
  «Decisiones de la implementación»), `18-reglas-asistente.md` («Garantías»).
- **Propuestas previas:** `2026-12-01-shape-lienzo.md` (§3.2 Inspector, §4 estados, §5 teclado,
  §6 accesibilidad, §12 criterios) y `composicion-lienzo.md` (§7.3 ficha en composición).
- **Hechos del núcleo que condicionan el diseño (observados en el código):**
  1. Las piezas viven en un **catálogo compartido** (`catalog/agents/<n>/…`). Guardar un perfil
     llama a `compose::decompose`, que escribe las piezas en el catálogo: **cambiar el archivo de
     una pieza cambia todos los perfiles que la usan**. Lo propio del perfil (en quién delega,
     conexiones, `providers`, modelo que sustituye) vive en `profile.toml`.
  2. Hoy no existe una orden para leer o guardar **una** pieza: solo `save_profile` (capa
     entera) y `save_assistant_changes`. Ver huecos en §10.
  3. Un guardado manual desde el Editor **no** hace respaldo; solo las escrituras del asistente
     (`backups/assistant-*`, garantía `backup`) y la política (historial de versiones).
  4. `AgentForm` convierte el archivo nativo en formulario (`convertNativeAgent`) y, al aceptar,
     **sustituye** el archivo nativo por uno generado: es la doble fuente que señala la persona.
- **Límites:** la maqueta se renderizó en Chrome sin interfaz (no en WKWebView ni WebKitGTK) a
  1440 × 900, 1180 × 780 y 1024 × 768; es evidencia visual de composición, no de comportamiento.
  Nada de esta propuesta se ha ejecutado en la aplicación. No se usaron Penpot ni Stitch.

## 1. Brief

**Problema (palabras de la persona, 2026-12-02):** el clic en un nodo abre una ficha que «se
pierde y genera un paso extra»; para cambiar solo `ui-designer` hay que entrar en «los ajustes
de todo». Quiere una vista dedicada a una pieza, no solo a los subagentes, y que los ajustes
completos sigan existiendo y lleven a esa misma vista.

**Decisiones ya tomadas con la persona (no se reabren):**

| | Decisión |
|---|---|
| a | Un clic en un nodo abre directamente la vista dedicada. Lo útil del Inspector pasa a la cabecera de la vista (el globo queda como decisión abierta D1) |
| b | Formato: **panel ancho a la derecha**, expandible a pantalla completa, para seguir viendo el lienzo y las conexiones resaltadas. No es un modal centrado |
| c | El Editor completo se conserva como **«Ajustes del perfil»** (menú de perfil y `⋯`); pulsar una pieza dentro de él abre la misma vista |
| d | **Una sola fuente por pieza:** el archivo de la pieza es el editor principal; los campos estructurados (modelo, descripción…) son su cabecera, sincronizada, sin formulario paralelo |

**Clasificación:** se conserva la identidad `lienzo-1`; se **reemplaza** un componente (el
Inspector pasa a ser la vista de pieza) y se **completa** el sistema con un editor de texto,
un pie de guardado y el modo pantalla completa. No cambia la navegación del marco (barra
superior, asistente, `⋯`, hojas).

**Resultado buscado:** de «clic → ficha → Editar → hoja del perfil → pestaña → Editar →
formulario» (6 pasos) a «clic → editar» (1 paso), con el lienzo y las conexiones de la pieza a
la vista, y una sola cosa que guardar por pieza.

## 2. Flujo de entrada y salida

### 2.1 Entradas

Todas abren **la misma vista** (`PieceView`) con la pieza y la pestaña indicadas. Si la vista ya
está abierta, se cambia el contenido sin repetir la animación de entrada.

| Desde | Gesto | Abre | Volver |
|---|---|---|---|
| Lienzo | Clic en un nodo | La pieza, pestaña «Archivo» (o la principal de su tipo, §4). Foco al título | — |
| Lienzo | `Intro`/`Espacio` en un nodo enfocado | Igual. En un grupo, además lo despliega (regla actual ≤ 8 hijos) | — |
| Lienzo | Clic en una etiqueta de conflicto | Variante «Conflicto» (§4.10) | — |
| Vista de lista (`role="tree"`) | `Intro` o clic en un elemento | Igual que en el lienzo | — |
| «Ir a…» (`⌘P`) | Elegir una pieza | Igual | — |
| Ajustes del perfil (hoja) | Clic en una fila de pieza | Se cierra la hoja y se abre la vista | Enlace «← Ajustes del perfil» en la cabecera: reabre la hoja en la misma pestaña |
| Asistente · `ProposalCard` | Enlace «Abrir» en la fila de cada pieza que toca la propuesta | La vista sustituye al panel del asistente (la conversación se conserva: `Assistant` sigue montado) | «← Asistente» |
| Asistente · `ConnectCard` | Tras «Conectar sin asistente» o guardar: enlace «Abrir ‹pieza›» en el aviso | Igual | «← Asistente» |
| Aplicar | Nombre de la pieza en una fila del plan (`nodeForOp`) | La vista, pestaña «Lo que se escribe» | «← Aplicar» |
| Grupo o Instrucciones (dentro de la vista) | Clic en una fila hija | La pieza hija en la misma vista | «← Skills», «← Instrucciones» |

El enlace de vuelta es de **un solo nivel** (de dónde se vino); no hay historial ni migas.

### 2.2 Salidas

| Gesto | Sin cambios | Con cambios sin guardar |
|---|---|---|
| `×` o `Esc` | Cierra; el foco vuelve al nodo (o al elemento que la abrió) | Confirmación en línea (§6): «Seguir editando» (foco) · «Descartar» · «Guardar» |
| Clic en otro nodo | Cambia de pieza | Confirmación en línea antes de cambiar |
| Clic en el fondo del lienzo | No cierra (se pierde contexto con facilidad; el fondo también sirve para desplazar) | — |
| Abrir asistente, Aplicar o Archivos | Los sustituye (un solo panel) | Confirmación en línea: el asistente trabaja sobre lo guardado |
| Cambiar de perfil o de ámbito | Cierra | Confirmación en línea |
| En pantalla completa, `Esc` | Vuelve al panel (primer `Esc`); el segundo cierra | Igual, y la confirmación si se cierra |

Nunca se pierden cambios sin una elección explícita.

### 2.3 Qué pasa con el Inspector actual

Desaparece como paso intermedio. `Inspector.tsx` se reconvierte en `PieceView` y su contenido
se reparte así:

| Elemento del Inspector | Nuevo sitio |
|---|---|
| Título, meta (tipo · capa) | Cabecera de la vista (igual: `lz-ph`) |
| Marcadores (`lz-note`) | Bajo la cabecera, uno por marcador, con **su acción dentro de la nota** («Comparar», «Definir variable», «Resolver con el asistente», «Probar de nuevo») |
| Frase (`lead`) | Solo en piezas no editables. En las editables la descripción es el campo «Cuándo usarlo» (sin duplicarla) |
| Filas de modelo por cliente | Resumen de la cabecera (`lz-kv`, 2–3 filas) con el **valor efectivo y su origen**: «sonnet · del archivo», «opus · solo en este perfil», «hereda · gpt-… del agente principal», «No se instala» |
| Primaria según el marcador | El pie tiene una sola primaria: «Guardar» en piezas editables; en las no editables, la acción que resuelve («Adoptar…», «Probar») |
| «Editar» | Desaparece: ya se está editando |
| «Ver archivo(s)» | Pestaña «Lo que se escribe» (y «Archivo» para la fuente) |
| «¿De dónde sale?» | Menú `⋯` y enlace en la nota de solo lectura; abre `lz-origin` bajo el resumen |
| «Probar» y su resultado | Menú `⋯`; el resultado (`ProbeResult`) aparece bajo el resumen, con tiempo y «Cancelar» |
| «Pedir un cambio» | Pie (botón silencioso) cuando no hay cambios; `⋯` siempre |
| Lista de un grupo | Variante «Grupo» (§4.8) |
| Ficha de conflicto | Variante «Conflicto» (§4.10) |

### 2.4 Convivencia con el resto del marco

- **Un solo panel no modal** (regla de `DESIGN.md`): la vista de pieza ocupa el hueco del
  Inspector. Asistente, Aplicar y Archivos la sustituyen y viceversa; las salidas con cambios
  sin guardar siguen §2.2.
- **Hojas modales** (Variables, Biblioteca, Adopción, Clientes y avisos, Reglas): se abren
  **encima** de la vista sin cerrarla (`<dialog>` en la capa superior). Al cerrarlas, el foco
  vuelve al control de la vista que las abrió («Definir variable», «Adoptar…»). Excepción:
  Ajustes del perfil, que cierra la vista (§2.1, D8).
- **Cajón de archivos:** sigue para «⋯ › Archivos» (todo lo que escribe Reins), la vista previa
  de una propuesta y la comparación desde Aplicar. Lo que hoy era «Ver archivo» de una pieza y
  «Comparar» de una deriva pasa a la pestaña «Lo que se escribe» de la vista.
- **Panel Aplicar:** se abre desde la barra superior («Aplicar n cambios») o desde el enlace del
  pie tras guardar («Revisar y aplicar»). Sustituye a la vista; si se llegó desde ella, Aplicar
  no ofrece volver (se terminó con la pieza).
- **Catálogo (izquierda):** convive con la vista solo si el lienzo libre queda ≥ 360 px (en la
  práctica, ventanas ≥ 1440 px). Si no, abrir la vista pliega el catálogo y `A` lo reabre (D7).
- **Barra del asistente y zoom:** con la vista abierta, la barra pasa a su forma compacta
  («Asistente ⌘K») y se centra en el lienzo libre; el grupo de zoom y «Ver como lista» se
  colocan a 16 px del borde izquierdo del panel (`right: ancho + 28px`). Ninguno queda debajo
  del panel (criterio `collide`).
- **Lienzo con la vista abierta:** el nodo lleva el anillo de selección; sus aristas quedan en
  `--edge-hot` y **sus etiquetas visibles** mientras la vista esté abierta (no solo al pasar el
  puntero); las demás aristas bajan al 30 %. Los nodos no se atenúan. Al pasar el puntero por
  otro nodo, el resaltado cambia temporalmente al de ese nodo. `region()` resta el ancho del
  panel y el lienzo se desplaza para dejar el nodo y sus vecinos a la vista
  (`ensureVisible`, 320 ms `--ease-io`).

## 3. Anatomía común

```text
┌ lz-panel lz-piece ─────────────────────────────────────── 640 px ┐
│ ← Ajustes del perfil                   (solo si se vino de algo) │
│ ui-designer                                         [⤢] [⋯] [×]  │  lz-ph · h2 16 px
│ Subagente · Perfil · catálogo personal                           │  meta 12 px
│ [nota de marcador con su acción]                     (0…n notas) │  lz-note
│ Claude Code   sonnet · del archivo                               │  lz-kv (resumen)
│ Codex         No se instala                                      │
│ ─ Archivo ─ En este perfil ─ Lo que se escribe ───────────────── │  Tabs
│                                                                  │
│  (contenido de la pestaña, se desplaza)                          │  lz-pb
│                                                                  │
│ ──────────────────────────────────────────────────────────────── │
│ También la usa «Prueba seguridad»: el cambio le llega también.   │  aviso de compartida
│ 2 cambios sin guardar        Ver cambios  [Descartar] [Guardar]  │  lz-pf
└──────────────────────────────────────────────────────────────────┘
```

- **Cabecera:** nombre (`h2`, foco al abrir), meta «Tipo · capa · procedencia» («catálogo
  personal», «Política «Equipo» · solo lectura», «Fuera de Reins»). Botones icono de 32 × 32:
  pantalla completa (`aria-pressed`), `⋯` (menú) y cerrar.
- **Menú `⋯`** (`Menu` de `lienzo/Menus.tsx`): «Pedir un cambio al asistente», «Probar»,
  «¿De dónde sale?», «Mostrar en Finder», separador, «Quitar de este perfil» (peligro;
  confirmación en línea; usa `removeFromProfile`/`editComposition`, nunca borra del catálogo).
  En grupos: «Desplegar/Plegar en el lienzo».
- **Pestañas** (piezas con archivo): **Archivo** (la fuente: cabecera en campos + cuerpo en el
  editor), **En este perfil** (composición: dónde se instala, conexiones, delegación, modelo
  que sustituye) y **Lo que se escribe** (archivos que genera en cada cliente, con estado
  «Al día / Actualizar al aplicar / Cambió fuera de Reins»).
- **Pie** (`lz-pf`, fijo): estado a la izquierda; a la derecha, sin cambios «Pedir un cambio»
  (silencioso); con cambios «Ver cambios» (enlace), «Descartar» (línea) y **«Guardar»**
  (primaria, `⌘S`). Primaria deshabilitada según `reins-disabled` (borde discontinuo +
  `aria-describedby` al motivo: «Sin cambios» o «Corrige 1 error para guardar»).
- **Pantalla completa** (captura `-full-1440.png`): ocupa todo bajo la barra superior; el lienzo
  queda oculto e `inert`. Dos columnas: izquierda 360 px (300 px por debajo de 1280) con el
  resumen y **En este perfil** siempre visible; derecha con las pestañas Archivo · Lo que se
  escribe y el pie. Es el mismo componente, reordenado.

## 4. Estructura por tipo de pieza

Regla de campos: **un campo existe en la vista solo si existe en el archivo de la pieza o en su
entrada de la composición**. Lo que el archivo tiene y la vista no sabe editar se lista en
«Otros campos del archivo · se editan en el texto».

| Tipo | Pestañas | «Archivo»: campos de cabecera | «Archivo»: editor | «En este perfil» | Primaria |
|---|---|---|---|---|---|
| Subagente, formato Reins (`agent.toml`) | Archivo · En este perfil · Lo que se escribe | Cuándo usarlo; modelo y esfuerzo por cliente; contrato (`details.lz-fold`) | `instructions` en Markdown | Se instala en; conexiones; delega en / recibe de; modelo solo en este perfil | Guardar |
| Subagente, archivo nativo (`claude.md` o `codex.toml`) | Igual | Las claves de su cabecera: `description`, `model`, esfuerzo; el resto, en «Otros campos» | Cuerpo del archivo (`developer_instructions` en Codex) | Igual | Guardar |
| Subagente con los dos archivos nativos | Igual + selector «Claude Code · Codex» (`Segmented`) sobre los campos | Los de cada archivo | El del archivo elegido | Igual | Guardar (los dos si cambiaron) |
| Skill | Igual | Nombre (solo lectura: es la carpeta); «Cuándo se carga» (`description`) | Cuerpo de `SKILL.md`; lista de los demás archivos (solo lectura, D4) | Para todos o precargada por qué subagentes; en Codex, roles que la desactivan | Guardar |
| MCP | Igual | Transporte (`Segmented` http/stdio); URL u orden y argumentos; credencial (nombre de variable, nunca el valor); variables; cabeceras (`HeaderRows`); extra por cliente (lista) | Sin cuerpo: «Texto completo» muestra `mcp/<n>.toml` | Para todos o solo un subagente; qué hacer en Codex | Guardar |
| Hook | Igual | Evento; filtro; tiempo máximo; orden (mono) | El script referido con `{dir}` (si hay varios, lista); si no hay script, sin cuerpo | Para todos o un subagente (Codex: solo para todos) | Guardar |
| Bloque de instrucciones | Archivo · Lo que se escribe | — | El `.md` con «Vista previa» (`Markdown`) | Posición en el orden | Guardar |
| Agente principal | Ajustes · Lo que se escribe | — (no tiene archivo propio) | — | La pestaña «Ajustes» es su composición: modelo y esfuerzo por cliente (`ModelPicker`, `EffortPicker`, `Resolved`), delegación activada, Claude → Codex, delega en (ordenable), instrucciones (ordenable) y piezas «para todos», cada fila abre su pieza | Guardar |

### 4.1 Subagente

- Captura `-panel-1440.png`. El resumen dice el modelo **efectivo** por cliente y su origen.
- **Modelo en dos sitios, sin contradicción silenciosa:** el campo «Modelo en Claude Code» de
  «Archivo» edita el archivo. «En este perfil › Modelo en este perfil» dice «Usa el del archivo
  (sonnet) · Sustituirlo solo aquí»; al sustituirlo, el campo del archivo muestra la ayuda «En
  este perfil se usa opus. Cámbialo en «En este perfil»». Si el núcleo instala el archivo nativo
  tal cual (sin aplicar la sustitución), «Sustituirlo solo aquí» se deshabilita con ese motivo
  (por comprobar en el núcleo; D2).
- **Contrato:** pertenece a la pieza; en «Archivo», plegado («Recibe 6 campos · devuelve 3
  secciones»). «En este perfil › Delegación» lo resume con un enlace «Ver» que abre ese
  plegado.
- **Conexiones:** filas `lz-list` (pieza · tipo · «Solo este subagente» / «Para todos» · aviso
  si un cliente no lo puede imponer, en texto). Cada fila abre la pieza conectada; «Desconectar»
  en su menú. «Añadir una pieza» abre el catálogo con este subagente como destino.

### 4.2 Skill

Como el subagente, con `SKILL.md`. «Lo que se escribe» enseña los enlaces
(`~/.claude/skills/<n>`, `~/.agents/skills/<n>`): sin contenido propio, el texto lo dice
(«Es un enlace a la carpeta del catálogo»).

### 4.3 MCP

La fuente es pequeña y estructurada: los campos van primero y «Texto completo» enseña el TOML.
«Lo que se escribe» usa `api.mcpPreview` por cliente (lo que hoy hace `McpPreview` en el
Editor). Marcador «Falta GITHUB_TOKEN»: su nota lleva «Definir variable», que abre la hoja
Variables enfocada encima de la vista.

### 4.4 Hook

El editor muestra el script (`api.hookScript`) porque es lo que de verdad se cambia; el TOML
queda en «Texto completo».

### 4.5 Instrucciones (nodo agregado)

El nodo «Instrucciones» no es una pieza: abre la variante **lista de bloques** en orden de
carga: primero los de la política (fila con candado, solo lectura en un perfil), después los
del perfil, ordenables (asa y `⌥` + ↑/↓, como en `composicion-lienzo.md` §7.3). Cada fila abre
su bloque en la misma vista («← Instrucciones»). En pantalla completa: lista a la izquierda,
bloque a la derecha. «Lo que se escribe» enseña el `CLAUDE.md`/`AGENTS.md` final
(`api.instructionsPreview`) con el margen de capa de `CodeView`. Cada bloque se guarda por
separado.

### 4.6 Agente principal

Su «Ajustes» reutiliza `GeneralTab` y `DelegationSection` (hoy en `Editor.tsx`), extraídos a un
módulo compartido. Guardar escribe solo la sección `[orchestrator]` (y `[delegation]`) del
perfil. «Lo que se escribe» es el modo `generated` de `FilesDrawer` con `node = "main"`.

### 4.7 Pieza corporativa vista desde un perfil personal

Captura `-readonly-1180.png`. Meta «Subagente · Política «Equipo» · solo lectura». Nota
`plain` con candado: «Lo decide la política «Equipo». Tu perfil no puede cambiarlo.» y
«¿De dónde sale?». Sin controles editables: los campos se muestran como `lz-kv` y el cuerpo con
`Code` (solo lectura), no como controles deshabilitados. Pie: «Solo lectura» y «Probar». «En
este perfil» lista qué subagentes de tu perfil delegan en ella (cada fila abre esa pieza). Si
existe una versión personal con el mismo nombre: nota «Tienes una versión personal; no se usa
mientras «Equipo» esté activa» con «Abrir mi versión». Editando el ámbito Política, la misma
pieza es editable con la vista normal.

### 4.8 Grupo de skills o de hooks

Variante lista (lo que hoy hace el Inspector): filtro si hay más de 8, «Con avisos (n)»
(`aria-pressed`), filas con su marcador. Clic en una fila abre la pieza («← Skills»). Sin pie
de guardado. `⋯ › Desplegar/Plegar en el lienzo`.

### 4.9 Fuera de Reins (subagente, MCP, skill, hook ajeno) y plugin

Meta «Subagente · Fuera de Reins». Nota `plain`: «Está instalado sin pasar por Reins: el cliente
lo carga, pero Reins no lo gestiona.» Filas por cliente con la ruta. Pestaña «Archivo»: el
archivo del cliente en solo lectura (`api.browsePreview`). Primaria **«Adoptar…»** (hoja
Adopción, a ser posible con este elemento marcado). `⋯`: «Mostrar en Finder», «Probar». Plugin
y hook ajeno: sin «Adoptar…»; primaria «Probar».

### 4.10 Conflicto (desde la etiqueta de una arista)

El contenido actual de la ficha de conflicto en el mismo panel: mensaje, evidencia (`lz-kv`),
«Cómo se resuelve», primaria «Resolver con el asistente» y enlaces «Abrir ‹pieza A›», «Abrir
‹pieza B›».

## 5. Una sola fuente por pieza

1. **El archivo es la verdad.** Los campos son una vista de su cabecera (frontmatter YAML de
   `claude.md`/`SKILL.md`, claves TOML de `codex.toml`/`agent.toml`/`mcp/<n>.toml`/`hook.toml`).
   No hay otro almacén ni un borrador paralelo.
2. **Sincronía en los dos sentidos, a través del núcleo** (principio 3 de `AGENTS.md`): editar un
   campo pide al núcleo el texto nuevo (`patch_piece_text`), que conserva el orden, los
   comentarios y las claves desconocidas; editar el texto pide al núcleo los campos
   (`piece_fields`, con 300 ms de espera tras teclear). La interfaz nunca serializa YAML ni TOML.
3. **Por defecto el editor muestra el cuerpo**; «Texto completo» (`aria-pressed`) muestra el
   archivo entero con su cabecera. Es el mismo archivo: no son dos versiones.
4. **Si el texto no se puede leer** (cabecera rota), los campos pasan a solo lectura con la nota
   «Corrige el archivo para editar los campos» y el error en su línea; el texto manda.
5. **Se elimina la conversión:** desaparecen «Pulsa Editar para verlo en el formulario»
   (`AgentSummary`) y el `AgentForm` que sustituía el archivo nativo por uno generado. Un
   archivo nativo se queda nativo. Pasar al formato de Reins, si se quiere, es una acción
   explícita y aparte (fuera de esta propuesta).
6. **Pieza frente a perfil:** lo que está en el archivo (pestaña «Archivo») afecta a todos los
   perfiles que usan la pieza; lo que está en «En este perfil» solo a este. Cada pestaña lo dice
   en su primera línea de ayuda, y el pie avisa si la pieza es compartida.

## 6. Estados

| Estado | Qué se ve | Pie | Anuncio |
|---|---|---|---|
| Cargando la pieza | Cabecera con nombre y meta (vienen del lienzo); contenido «Leyendo ui-designer…» y, tras 2 s, segundos transcurridos | Oculto | — |
| Error al leer | `lz-note err`: «No se pudo leer ‹ruta›: ‹error›» y «Reintentar» | Oculto | `role="alert"` |
| Sin cambios | Contenido normal | «Al día en Reins» (o «Guardado · falta aplicar», ver abajo) · «Pedir un cambio» · Guardar deshabilitado | — |
| Editando con cambios | Igual; los campos cambiados no se marcan con color (el recuento basta) | «n cambios sin guardar» (texto `--ink`) · Ver cambios · Descartar · **Guardar** | — |
| Ver cambios | El editor pasa a diferencia (`Code` + `lineDiff`, signos + / −) de lo guardado frente a lo editado; «Seguir editando» | Igual | — |
| Confirmar salida | `lz-ask1` sobre el pie: «Tienes cambios sin guardar en ui-designer.» · Seguir editando (foco) · Descartar · Guardar | — | — |
| Error de validación (campo) | Mensaje bajo el campo (`TextField` con `error`) | Guardar deshabilitado, motivo «Corrige 1 error para guardar» | — |
| Error de validación (texto) | Número de línea en `--err` en el canal del editor y mensaje bajo el editor («Línea 3: falta cerrar la cabecera»), enlazado con `aria-describedby` | Igual | — |
| Guardando | Botón «Guardando…» deshabilitado; tras 2 s, segundos | — | — |
| El núcleo rechaza | `lz-note err` sobre el pie con el texto del núcleo; los cambios siguen en el editor | Guardar disponible | `role="alert"` |
| **Guardado · falta aplicar** | El pie dice «Guardado en Reins · falta aplicar» con «Revisar y aplicar»; la barra superior enseña «Aplicar n cambios»; «Lo que se escribe» marca «Actualizar al aplicar» | Sin primaria de guardado | «Guardado en Reins. Falta aplicar.» (cortés) |
| Propuesta del asistente sobre esta pieza | Nota `plain` «La propuesta P1 cambia esta pieza. No se escribe nada hasta guardarla en el asistente.» con «Ver la propuesta» | Normal | — |
| Cambió fuera de Reins (deriva) | Nota con rombo: «Alguien editó ‹~/.claude/agents/ui-designer.md›.» con «Comparar» → «Lo que se escribe» en modo comparación (− disco · + Reins) y «Sustituir por la versión de Reins» (`takeOver`, no escribe hasta aplicar). Para archivos nativos literales, además «Traer lo del disco a la pieza» (carga el texto como cambios sin guardar; D11) | Normal | — |
| Conflicto (`17-conflictos`) | Nota con triángulo y el mensaje; «Resolver con el asistente» y «Abrir ‹otra pieza›» | Normal | — |
| **Cambió mientras editabas** | Al guardar, el archivo de la pieza ya no es el que se abrió (huella distinta): `lz-note err` «Cambió mientras editabas. Alguien guardó otra versión de este archivo. No se ha guardado nada.» · «Ver las dos versiones» · «Recargar y perder mis cambios» · «Guardar encima». Captura `-conflict-1440.png`. Se llama así para no confundirlo con «Conflicto» del vocabulario de nodos | Guardar disponible | `role="alert"` |
| Solo lectura por política | §4.7 | «Solo lectura» · Probar | — |
| Referencia rota (pieza corporativa de un corporativo inactivo) | Nota con aspa: «Esta pieza viene de «Equipo», que no está activo: no se instala.» | Solo «Quitar de este perfil» en `⋯` | — |
| Probar | Bajo el resumen: «Probando en los clientes · 12 s · Cancelar» y después el resultado por cliente (`ProbeResult`) | Normal | Resultado (cortés) |

## 7. Guardado

- **Qué se guarda:** lo de **esta** pieza y nada más: su archivo o archivos del catálogo (o del
  catálogo del corporativo en el ámbito Política) y, si cambió algo de «En este perfil», su
  entrada en la composición del perfil. En una sola operación atómica: o se escribe todo o nada.
- **Cuándo:** solo al pulsar «Guardar» o `⌘S`. Sin guardado automático. Cambiar de pestaña no
  guarda ni descarta.
- **Confirmación:** el gesto «Guardar» es la confirmación (la persona escribió el cambio). «Ver
  cambios» enseña la diferencia antes, sin obligar. Las garantías de `18-reglas-asistente.md`
  (`confirm`, `backup`, `preview`) siguen rigiendo **solo al asistente**, sin cambios.
- **Respaldo:** cada guardado manual copia antes la versión anterior de los archivos que
  sobrescribe en `backups/piece-<fecha>/` (hueco H3; hoy el guardado manual no respalda). En el
  ámbito Política, además, se archiva la versión como ya hace `save_policy_text`.
- **Pieza compartida:** si otros perfiles usan la pieza, el pie lo dice antes de guardar
  («También la usa «Prueba seguridad»: el cambio del archivo le llega también»). No se pide una
  confirmación extra (D5).
- **Nada llega a los clientes al guardar.** Lo que falta aplicar se ve en tres sitios: el pie
  («Guardado en Reins · falta aplicar» + «Revisar y aplicar»), la barra superior («Aplicar n
  cambios», ya existente) y la pestaña «Lo que se escribe» («Actualizar al aplicar» por
  archivo). Aplicar sigue en el panel Aplicar, con su vista previa y respaldo.

## 8. Ajustes del perfil (el Editor completo)

- Se renombra «Editar el perfil completo» → **«Ajustes del perfil»** (menú de perfil y `⋯`;
  «Editor del perfil» en «Ir a…»). Sigue siendo una hoja `editor`.
- Las pestañas Subagentes, MCP, Skills, Hooks e Instrucciones pasan a ser **listas**: cada fila
  (nombre, tipo, marcador) abre la vista de pieza (§2.1). «Añadir» y «Quitar» se quedan.
- **Se retiran del Editor** `AgentForm`, `McpForm`, `HookForm`, las ediciones en línea de
  `SkillsTab` y la parte de agente principal de `GeneralTab`: viven en la vista de pieza. Así no
  hay dos formularios para lo mismo.
- Se quedan: General (nombre del perfil, clientes de destino, activación), Variables y Avanzado
  (texto de `profile.toml`).
- Si la hoja tiene cambios sin guardar al pulsar una fila, aparece su confirmación actual
  (`.confirm`): «Guardar», «Descartar» o «Seguir aquí».

## 9. Mapa de componentes

Orden: reutilizar → componer → extender → crear.

| Necesidad | Existente (ruta) | Uso / variante | Carencia | Ampliación mínima |
|---|---|---|---|---|
| Contenedor del panel | `.lz-panel` + `.lz-side` (`styles/lienzo.css`) | Mismo papel, sombra, radio 14, entrada `lz-side-in` | Ancho 400 y alto según contenido; el editor necesita alto fijo | **Extender:** `.lz-piece` (`top:60px; bottom:12px; width:640px`; 560 px entre 1100 y 1279) y `.lz-piece.full` (`inset:48px 0 0 0`, sin radio ni sombra) |
| Cabecera | `.lz-ph` (`h2` + `.meta`), `Head` (`Inspector.tsx`) | Igual | Enlace de vuelta y tres botones | **Componer:** `.lz-back` (12 px, `--muted`, icono `chev` girado) + `.lz-btn.icon` × 3 |
| Iconos | `Icon` (`lienzo/Icon.tsx`) | `x`, `dots`, `chev`, `lock`, `rhomb`, `tri`, `key`, `error`, `ring`, `plus` | Pantalla completa / volver | **Extender:** `expand` y `collapse` (14 × 14, trazo 1,4, `currentColor`) |
| Notas de marcador | `.lz-note` `warn`/`err`/`plain`/`ok` | Igual, con la acción dentro | — | Reutilizar |
| Resumen | `.lz-kv` | 2–3 filas, columna de 96 px | — | Reutilizar |
| Pestañas | `Tabs` (`components.tsx`, clases `.tabs/.tab` de `app.css`) | Archivo · En este perfil · Lo que se escribe | Sin `aria-controls`, sin flechas ni tabindex itinerante | **Extender** `Tabs`: `aria-controls`, `id` por pestaña, ← → / Inicio / Fin, `tabindex` itinerante |
| Campos | `TextField`, `SelectField` (`components.tsx`), `.lz-form` | Con `error` y `hint` (`aria-describedby`) | Rejilla de dos columnas | **Componer:** `.lz-fields` (2 columnas, `.wide` ocupa las dos) |
| Modelo y esfuerzo | `ModelPicker`, `EffortPicker`, `Resolved` (`pickers.tsx`) | Por cliente, con «Heredar» | — | Reutilizar |
| Clientes de destino | `ProviderChecks` (local en `Editor.tsx`) | «Se instala en» | No exportado | **Extraer** a `pickers.tsx` |
| Cabeceras HTTP de MCP | `HeaderRows`, `McpPreview` (locales en `Editor.tsx`) | MCP | No exportados | **Extraer** a un módulo de piezas |
| Agente principal | `GeneralTab`, `DelegationSection` (`Editor.tsx`) | Pestaña «Ajustes» del agente principal | Acoplados al borrador de la capa entera | **Extraer** con `draft`/`update` acotados a `[orchestrator]` |
| Editor de texto | — (hoy `TextField multiline mono` y el `textarea` de `AdvancedTab`) | Cuerpo del archivo | No hay canal de números ni marcas por línea | **Crear** `CodeEditor`: `textarea` + canal de números con la métrica de `.lz-code` (12,5/1,6 mono, canal 44 px, `--code-bg`, borde `--control-border`, foco `--accent`); marca de error por línea en `--err`; sin dependencias nuevas. Clase `.lz-editor` |
| Texto en solo lectura | `Code` (`lienzo/Code.tsx`) | Corporativa, ajena, «Lo que se escribe» | — | Reutilizar |
| Diferencias | `Code` + `lineDiff` + `compact` | «Ver cambios», comparación de deriva, «Ver las dos versiones» | — | Reutilizar |
| Vista previa Markdown | `Markdown` (`markdown.tsx`) | Bloques de instrucciones | — | Reutilizar |
| Instrucciones finales con capas | `CodeView` (`markdown.tsx`) | «Lo que se escribe» de Instrucciones | Margen de capa pendiente en `DESIGN.md` | Extender (ya previsto en `DESIGN.md`) |
| Archivos generados por pieza | Lógica de `FilesDrawer` (modo `generated`, `compare`) y `.lz-d-list`/`.lz-d-view` | Pestaña «Lo que se escribe» | La lógica vive dentro del componente del cajón | **Extraer** un hook `usePieceFiles(nodeId)`; el cajón y la vista lo comparten |
| Listas (conexiones, grupo, bloques) | `.lz-list`, `.lz-group-tools` | Igual | Asa de orden (prevista en `composicion-lienzo.md` §7.3) | Reutilizar + icono `grip` ya propuesto allí |
| Plegado del contrato | `details.lz-fold` | Contrato del subagente | — | Reutilizar |
| Pie | `.lz-pf` (definido en `lienzo.css`) | Estado + acciones | Estado a la izquierda y aviso de compartida | **Componer:** `.state`, `.state.dirty`, `.shared` |
| Confirmación en línea | `.lz-ask1` (asistente) | Salida con cambios, quitar del perfil | — | Reutilizar |
| Menú de acciones | `Menu` (`lienzo/Menus.tsx`) | `⋯` de la vista | — | Reutilizar |
| Probar | `ProbeResult`, `Elapsed` (`Inspector.tsx`) | Bajo el resumen | — | Mover a `PieceView` |
| ¿De dónde sale? | `.lz-origin` + `originText` (`Inspector.tsx`) | Igual | — | Mover |
| Selector de archivo nativo | `.lz-seg` / `Segmented` | «Claude Code · Codex» | — | Reutilizar |
| Volver al asistente | `.lz-a-head` (`Assistant.tsx`) | Enlace «← ui-designer» cuando se pidió desde la vista | — | Componer con `.lz-back` |
| Hojas encima | `Sheet` (`lienzo/Sheet.tsx`) | Variables, Adopción… sobre la vista | — | Reutilizar |

`Inspector.tsx` se sustituye por `lienzo/PieceView.tsx` (mismo hueco en `App.tsx`:
`panel === "piece"`). `InspectTarget` se amplía con `{ type: "piece", id, tab?, from? }`.

## 10. Huecos del núcleo (especificar en `docs/spec/` antes de construir)

| Id | Qué falta | Por qué |
|---|---|---|
| H1 | `read_piece(scope, kind, name)` → archivos `{ path, text, hash }`, campos leídos, claves desconocidas, entrada de la composición en este perfil, perfiles que la usan, `editable` y motivo | Hoy solo se lee el perfil entero; la vista necesita la pieza, su huella y su uso |
| H2 | `piece_fields(kind, text)` y `patch_piece_text(kind, text, field, value)` | Sincronía campos ↔ texto en el dominio, conservando formato y claves desconocidas (`frontmatter.rs` y `toml_edit`, que ya es dependencia de `core`) |
| H3 | `save_piece(scope, kind, name, files[{ path, text, expected_hash }], composition_patch)` validado, atómico, con respaldo `backups/piece-*` y archivo de versión en la política; se niega con `changed_since_read` si la huella no coincide | Guardar por pieza sin reescribir el perfil; estado «Cambió mientras editabas» |
| H4 | `editComposition` con operaciones `set` (clientes de destino, modelo que sustituye, exclusividad) | «En este perfil» sin pasar por la capa entera |
| H5 | (Opcional, D11) traer el contenido del disco de un archivo nativo literal a la pieza | «Traer lo del disco a la pieza» en la deriva |
| H6 | Confirmar si el modelo que sustituye el perfil se aplica a un subagente con archivo nativo literal | Decide si «Sustituirlo solo aquí» se ofrece (D2) |

## 11. Adaptación

La ventana mínima de la aplicación es 860 × 560 (`tauri.conf.json`, `DESIGN.md`): **390 px no
aplica**.

| Ancho | Vista de pieza | Lienzo | Otros |
|---|---|---|---|
| ≥ 1440 | Panel de 640 px a la derecha (12 px del borde, de 60 px arriba a 12 px abajo) | Libre ≈ 776 px; nodo y vecinos a la vista | Catálogo puede convivir (D7); barra compacta centrada en el lienzo libre |
| 1280–1439 | Panel de 640 px | Libre ≥ 616 px | Catálogo se pliega al abrir la vista |
| 1100–1279 (incluye 1180 × 780, el tamaño por defecto) | Panel de 560 px | Libre ≥ 516 px | Igual; zoom a la izquierda del panel |
| < 1100 (1024 × 768, 860 × 560) | Se abre **en pantalla completa** (columna izquierda 300 px). El botón «Ver en el lienzo» la reduce a la hoja inferior de `DESIGN.md` (`min(50 %, 420 px)`) con cabecera, notas y resumen, y «Editar» para volver a pantalla completa | Visible solo con la hoja inferior | Cumple la regla de ventana estrecha sin meter un editor en 360 px de alto |
| 860 × 560 | Pantalla completa en **una** columna: «En este perfil» vuelve a ser pestaña | — | El pie fijo nunca tapa el último campo (relleno inferior igual a su alto) |

Rutas largas con `overflow-wrap:anywhere`; nombres de pieza largos en el `h2` hacen salto de
línea (no elipsis: aquí el nombre completo debe verse).

## 12. Accesibilidad

- **Contenedor:** `<aside aria-labelledby="pv-title">` en panel; en pantalla completa
  `<section aria-labelledby>` y el lienzo con `inert` (no se puede tabular a nodos ocultos).
- **Foco:** al abrir, al `h2` (`tabindex=-1`, sin anillo, regla existente). Al cerrar, al nodo,
  fila o control que la abrió. Al cambiar de pieza dentro de la vista, al nuevo `h2`. Al
  confirmar salida, a «Seguir editando».
- **`Esc`**, en orden: menú `⋯` → confirmación en línea (la cancela) → con cambios, muestra la
  confirmación → pantalla completa a panel → cierra. Dentro del `CodeEditor`, `Esc` sigue esa
  misma regla (no se usa para otra cosa); `Tab` mueve el foco (no inserta tabulación; la
  sangría se escribe con espacios), para no atrapar el teclado.
- **Teclas:** `⌘S` guarda con la vista abierta y sin hoja modal encima (hoy no hay otro uso de
  `⌘S`; comprobar el menú nativo de Tauri). Pestañas con ← → / Inicio / Fin. Teclas de una
  letra (`C`, `L`, `O`, `A`) siguen limitadas al lienzo y la lista: no actúan con el foco en la
  vista.
- **Nombres:** botón pantalla completa `aria-pressed` y nombre «Pantalla completa» / «Volver al
  lienzo»; `⋯` «Más acciones de ‹pieza›»; editor `aria-label` «Instrucciones de ‹pieza› (cuerpo
  de claude.md)»; canal de números `aria-hidden`; error de línea enlazado con
  `aria-describedby`.
- **Anuncios:** guardado, aplicado y resultado de «Probar» con `role="status"`; rechazo del
  núcleo, error al leer y «Cambió mientras editabas» con `role="alert"`.
- **Estados:** forma + texto siempre (marcadores con su icono y su frase). El estado «con
  cambios» se dice con texto («2 cambios sin guardar»), no con un punto de color.
- **Objetivos:** botones de 32 px; enlaces del pie y de notas con área ≥ 24 × 24; casillas con
  su etiqueta como objetivo.
- **Contraste:** solo pares ya comprobados en `DESIGN.md`. Nuevo uso a verificar con colores
  computados: borde `--control-border` del editor sobre `--surface` (3,4:1 oscuro, 3,5:1 claro)
  y números del canal (`--muted`) sobre `--code-bg` (5,7:1 oscuro, 6,2:1 claro).

## 13. Movimiento

Tokens de `DESIGN.md`; solo `transform`, `opacity` y `clip-path`.

| Qué | Animación | Duración y curva | Movimiento reducido |
|---|---|---|---|
| Abrir la vista | `lz-side-in` existente: `translateX(24px)` → 0 + opacidad; el lienzo se desplaza para dejar el nodo a la vista | 220 ms `--ease-out`; desplazamiento 320 ms `--ease-io` | Aparece; el lienzo salta |
| Cambiar de pieza con la vista abierta | Solo opacidad del contenido (0,4 → 1); la caja no se mueve | 120 ms `--t-fast` | Directo |
| Cambiar de pestaña | Sin animación | — | — |
| A pantalla completa y vuelta | La caja cambia al instante (no se animan tamaños); el contenido entra con opacidad y el lienzo sale con opacidad | 120 ms | Directo |
| Aristas y etiquetas del nodo abierto | Opacidad, como el foco de vecinos | 120 ms | Directo |
| Notas de marcador y confirmación en línea | Aparecen con opacidad | 120 ms | Directo |
| Guardado | Sin animación propia; el texto del pie cambia. «El nodo confirma» sigue reservado a aplicar | — | — |

## 14. Delta para `DESIGN.md` (lo publica el principal si se aprueba)

- **Paneles:** «Inspector y Aplicar 400 px» → «Vista de pieza 640 px (≥ 1280) y 560 px
  (1100–1279), alto completo; pantalla completa a demanda y por defecto por debajo de 1100 px.
  Aplicar 400 px».
- **Estados e interacción:** fila «Nodo · Seleccionado» → «anillo; vista de pieza abierta; sus
  aristas en `--edge-hot` y sus etiquetas visibles mientras siga abierta». Nuevo estado de
  edición «Cambió mientras editabas» (no es un marcador de nodo).
- **Catálogo:** «Inspector» → «`PieceView`»; nuevos `CodeEditor` (`.lz-editor`), `.lz-piece`,
  `.lz-fields`, iconos `expand` y `collapse`.
- **Hacer:** «Una sola fuente por pieza: el archivo de la pieza; los campos son su cabecera».
  **Evitar:** «Formularios paralelos a un archivo».
- **Spec 16, «Interacción»:** «Intro abre **un** inspector» → «Intro (o un clic) abre la vista de
  la pieza».
- **`reins-one-panel`:** la lista pasa a «Vista de pieza, Asistente, Aplicar o Archivos».

## 15. Criterios de aceptación (para el browser-tester)

Tamaños del producto: 1440 × 900, 1180 × 780, 1024 × 768 y 860 × 560; ambos temas; en WKWebView
(memoria del proyecto: validar en el WebKit del sistema). Datos de ejemplo marcados. **Nada de
esto se ha ejecutado.**

| Id | Criterio | Cómo se comprueba |
|---|---|---|
| `overflow` | Sin desplazamiento horizontal; el panel y la pantalla completa dentro de la ventana en los cuatro tamaños | `scrollWidth <= clientWidth`; caja de `.lz-piece` |
| `collide` | Con la vista abierta, ni la barra del asistente, ni el zoom, ni «Ver como lista», ni el nodo seleccionado quedan bajo el panel | Cajas de `.lz-abar`, `.lz-zoom`, `.lz-node.sel` frente a `.lz-piece` en 1440 y 1180 |
| `target-size` | Todo control de la vista ≥ 24 × 24 a 860 × 560 | Medida |
| `contrast` | Texto ≥ 4,5:1; borde del editor y de campos ≥ 3:1 en ambos temas | Colores computados |
| `focus` | Al abrir, foco en el `h2`; orden cabecera → notas → pestañas → contenido → pie; al cerrar, foco al nodo de origen; anillo visible en todo | Recorrido con `Tab` |
| `reduced-motion` | Con la preferencia: la vista aparece sin desplazamiento, el lienzo salta, el cambio de pieza no tiene fundido | Emulación y captura |
| `copy-tells` | Textos de §6 tal cual; sin señales de `voice.md` | Lectura |
| `real-content` | Fuera del modo de ejemplo, rutas, perfiles que comparten y modelos salen del núcleo | Revisión con un perfil real |
| `reins-one-panel` | Nunca dos de Vista de pieza, Asistente, Aplicar o Archivos | Abrir cada uno desde la vista y al revés |
| `reins-piece-one-click` | Un clic en un nodo editable deja el editor de su archivo visible y editable, sin otro paso | Clic en `ui-designer`; el `textarea` está en el viewport y no es `readonly` |
| `reins-piece-context` | Con la vista abierta en 1440 y 1180, el nodo seleccionado y sus vecinos están dentro del lienzo libre y sus etiquetas de arista son visibles | Cajas y opacidad de `.lz-elabel` |
| `reins-piece-single-source` | Cambiar «Cuándo usarlo» actualiza `description` en «Texto completo» y al revés; no existe otro formulario para la pieza (ni en Ajustes del perfil) | Interacción + búsqueda de formularios en la hoja |
| `reins-piece-save-scope` | Guardar escribe solo los archivos de la pieza (y su entrada en la composición si cambió) y deja un respaldo; nada en los clientes | Comparar `$REINS_HOME` y `~/.claude`/`~/.codex` antes y después (directorio temporal) |
| `reins-piece-dirty` | Con cambios: `Esc`, `×`, otro nodo, abrir el asistente o cambiar de perfil muestran la confirmación; nada se pierde sin elegir | Interacción |
| `reins-piece-pending` | Tras guardar: pie «Guardado en Reins · falta aplicar», «Aplicar n cambios» en la barra, «Actualizar al aplicar» en la pestaña | Captura |
| `reins-piece-changed` | Si el archivo cambia en el disco entre abrir y guardar, aparece «Cambió mientras editabas» y no se escribe | Modificar el archivo del catálogo durante la prueba |
| `reins-piece-readonly` | Pieza corporativa en un perfil personal: sin controles editables ni «Guardar»; motivo visible | Inspección |
| `reins-piece-settings` | Desde Ajustes del perfil, una fila abre la misma vista; «← Ajustes del perfil» vuelve a la misma pestaña | Interacción |
| `reins-piece-full` | Pantalla completa: lienzo `inert`; primer `Esc` vuelve al panel, segundo cierra; por debajo de 1100 abre en pantalla completa | Interacción y tamaños |
| `reins-keyboard` | Además de lo existente: `⌘S` guarda; flechas en pestañas; `C`/`L`/`O`/`A` no actúan con el foco en la vista | Interacción |
| `reins-disabled` | «Guardar» deshabilitado con borde discontinuo y `aria-describedby` al motivo | Inspección |

## 16. Decisiones abiertas

| Id | Decisión | Recomendación |
|---|---|---|
| D1 | ¿Globo al pasar el puntero por un nodo con su descripción? | **No en esta versión.** El clic ya da todo en un paso; un globo añade ruido al lienzo y no funciona con teclado sin más trabajo |
| D2 | El campo de modelo de «Archivo» edita el archivo; ¿y la sustitución por perfil? | Editar el archivo por defecto; sustituir solo desde «En este perfil», con el origen escrito en los dos sitios. Con archivo nativo literal, deshabilitada si el núcleo no la aplica (H6) |
| D3 | Subagente con `claude.md` y `codex.toml` | Campos por archivo con selector de cliente; si la descripción difiere, nota «Es distinta en Codex» con «Usar esta en los dos» |
| D4 | ¿Editar los demás archivos de una skill (scripts, referencias)? | Solo lectura en esta versión, con «Mostrar en Finder»; después, el mismo `CodeEditor` con la lista de archivos |
| D5 | Pieza compartida por varios perfiles | Avisar en el pie y no pedir más; más adelante, «Guardar como copia para este perfil» |
| D6 | Respaldo en el guardado manual | Siempre (`backups/piece-*`), independiente de las garantías del asistente |
| D7 | Catálogo y vista a la vez | Solo si el lienzo libre queda ≥ 360 px; si no, la vista pliega el catálogo |
| D8 | Desde Ajustes del perfil: ¿cerrar la hoja y abrir el panel, o abrir la vista dentro de la hoja? | **Cerrar la hoja y abrir el panel** con «← Ajustes del perfil»: un único sitio para la pieza, un solo dueño del estado de edición y el lienzo resaltado |
| D9 | `Esc` en pantalla completa | Dos pasos: primero vuelve al panel, después cierra |
| D10 | «Ajustar en el editor» de una propuesta del asistente | Si la propuesta toca una sola pieza, abrir su vista con el texto propuesto como cambios sin guardar; si toca varias, Ajustes del perfil como hoy |
| D11 | Deriva de un archivo nativo literal: ¿ofrecer «Traer lo del disco a la pieza»? | Sí, solo para archivos literales (la copia es exacta); para los generados, solo «Sustituir» |
| D12 | ¿Recordar el último modo (panel o pantalla completa)? | Sí, durante la sesión; por debajo de 1100 px, siempre pantalla completa |
| D13 | ¿Abrir desde el catálogo una pieza que el perfil aún no usa? | Sí, más adelante: misma vista sin «En este perfil» y primaria «Añadir a este perfil» |
| D14 | Atajo para pantalla completa | Ninguno por ahora (solo el botón); evitar choques con atajos nativos |

## 17. Artefactos

- `docs/design/proposals/2026-12-02-vista-pieza.md` (este documento).
- `docs/design/proposals/2026-12-02-vista-pieza.html`: estados `#panel`, `#full`, `#narrow`,
  `#readonly`, `#conflict`.
- Capturas (Chrome sin interfaz, tema oscuro, datos de ejemplo):
  `2026-12-02-vista-pieza-panel-1440.png`, `-full-1440.png`, `-narrow-1024.png`,
  `-readonly-1180.png`, `-conflict-1440.png`.
