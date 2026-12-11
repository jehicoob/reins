# Propuesta 2026-11 · Revisión de la interfaz y capa «Trabajar»

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

- **Estado:** pendiente de aprobación. No es el contrato de diseño; no existe aún un
  `DESIGN.md` aprobado. Si se aprueba, el agente principal publica las decisiones.
- **Fecha:** 2026-11-29.
- **Alcance:** marco general (shell), navegación, espaciado, tipografía, asistente,
  selector de modelo y esfuerzo, indicadores de delegación y una nueva capa de
  interacción («Trabajar»). Sin código de producción.
- **Artefactos:** capturas en [`2026-11-revision-interfaz/capturas/`](2026-11-revision-interfaz/capturas/)
  y dos maquetas estáticas:
  [`maqueta-configurar.html`](2026-11-revision-interfaz/maqueta-configurar.html) y
  [`maqueta-trabajar.html`](2026-11-revision-interfaz/maqueta-trabajar.html).

## 1. Evidencia y límites

Fuentes inspeccionadas: `app/src/App.tsx`, `app/src/components.tsx`,
`app/src/styles/{app,brand,theme}.css`, `app/src/views/{Editor,AssistantPanel,FileBrowser}.tsx`,
`app/src/types.ts`, `app/package.json`, `app/e2e/mock-tauri.js` y `docs/spec/05, 08, 13, 14`.

Capturas reales tomadas con `playwright-cli` sobre `http://localhost:5173/e2e/index.html`
(sustituto IPC con datos generados por el CLI; respuestas de agentes simuladas), tema
oscuro, el 2026-11-29:

Las capturas del Resumen (01 y 02) se eliminaron porque mostraban rutas del equipo local.

| Captura | Pantalla | Ancho |
|---|---|---|
| `03-editor-general-asistente-1440.png` (página completa) y `03b-…-viewport.png` | Editor › General con asistente | 1440×900 |
| `04-editor-subagentes-1440.png` | Editor › Subagentes | 1440×900 |
| `05-subagente-formulario-1440.png` (página completa) | Formulario de subagente adoptado | 1440×900 |
| `06-mapa-1440.png` (página completa) | Mapa | 1440×900 |
| `07-perfiles-1440.png` | Perfiles | 1440×900 |
| `08-perfiles-820.png` | Perfiles, ventana estrecha | 820×900 |
| `09-asistente-820.png` | Asistente superpuesto | 820×900 |
| `10-cambios-1440.png` | Cambios | 1440×900 |
| `11-configuracion-1440.png` | Configuración efectiva | 1440×900 |
| `m1…m6-*.png` | Maquetas de esta propuesta | 2000 / 1440 / 820 |

Límites:

- Es Chromium sin interfaz, no el WebView de Tauri. La monoespaciada se ve como Courier
  porque `ui-monospace` no se resuelve aquí; en WebKit de macOS debería ser SF Mono. No
  se ha observado la app en Tauri.
- Las capturas de página completa muestran la barra lateral y el asistente cortados a
  100vh: es un efecto de `position: sticky` en ese modo de captura, no un defecto.
- El Markdown sin renderizar del asistente no aparece en las capturas porque las
  respuestas simuladas no contienen Markdown; se confirma en el código (hallazgo C3).
- No se han medido contrastes con herramienta ni se ha recorrido el teclado de forma
  sistemática. Las maquetas son HTML estático: no prueban comportamiento.

## 2. Diagnóstico priorizado

Severidad: **crítico** impide o confunde la tarea principal; **alto** degrada de forma
visible la comprensión o la coherencia; **medio** pulido con impacto real.

### Crítico

**C1 · El contenido no se centra y deja un vacío enorme.**
`.main` tiene `max-width: 1040px` y es un elemento de la rejilla sin centrar
(`app.css`, regla `.main`). A 2000 px quedan ~750 px vacíos a la derecha (`01`). Con el
asistente abierto, la tercera columna es `minmax(340px, 400px)` y el contenido sigue
anclado a la izquierda: ~380 px de hueco entre contenido y panel (`02`).
*Corrección:* un contenedor interno centrado (`margin-inline: auto`) con ancho según el
tipo de página, calculado sobre el espacio que queda tras la navegación y el asistente
(§5). *Cierre:* con o sin asistente, la diferencia entre margen izquierdo y derecho del
contenedor dentro de su área es ≤ 1 px a 2000, 1440 y 1280.

**C2 · El modelo y el esfuerzo no se pueden elegir ni entender.**
El modelo del orquestador es texto libre sin sugerencias (`Editor.tsx`, `GeneralTab`) y
el del subagente es texto libre con `datalist` (`AgentForm`), que en WebKit apenas se
descubre. «Hereda», «inherit», «Vacío significa que se mantiene el actual» y «Sin
definir» no dicen **qué valor real** se usa ni de dónde viene (`03`, `05`). El mapa
muestra literalmente «Claude Code: inherit» (`06`) y «Configuración efectiva» omite el
esfuerzo y la delegación cuando no están fijados (`11`). Para una persona no técnica la
pantalla no responde a «¿con qué modelo trabaja esto?».
*Corrección:* §7 y §8. *Cierre:* cada valor heredado muestra el valor resuelto y su
origen, o «desconocido» cuando Reins no puede saberlo.

**C3 · El asistente es transitorio, duplica controles y no renderiza Markdown.**
- La respuesta se pinta como `<p>{message.text}</p>` con `white-space: pre-wrap`
  (`AssistantPanel.tsx`, `.bubble p` en `app.css`): `**negritas**` y listas salen
  literales. Ya existe `react-markdown` + `remark-gfm` en `FileBrowser.tsx`
  (`MarkdownPreview`), con enlaces e imágenes neutralizados.
- Dos controles para lo mismo: «Asistente/Ocultar asistente» en la cabecera y «Cerrar»
  en el panel (`02`, `03b`).
- La propuesta se explica solo con un diff TOML (`02`): la persona no técnica no sabe
  qué cambia.
- Bajo 1180 px el panel se superpone sin fondo ni gestión de foco (`09`).
- Cambiar de perfil en el selector del panel borra la conversación sin aviso
  (`changeTarget` vacía `messages`).
*Corrección:* §6. *Cierre:* respuesta de prueba con negrita, lista y código renderizada
sin asteriscos; un único control de abrir/cerrar; la propuesta muestra un resumen en
lenguaje natural antes del TOML.

### Alto

**A1 · Navegación plana de 11 secciones con solapamientos.**
Cuatro formas de ver el estado (Resumen, Mapa, Configuración, Inventario) y dos de editar
perfiles (Perfiles y Editor, cada una con su propio selector de perfil). Bajo 900 px la
barra se vuelve horizontal y esconde Configuración, Inventario y Ajustes fuera de la
pantalla (`08`). El paso clave del flujo, **aplicar los cambios pendientes**, no se
señala en ningún sitio global: hay 2 cambios pendientes y «Cambios» no muestra nada
(`10`). *Corrección:* §4.

**A2 · La jerarquía tipográfica se colapsa: casi todo es negrita.**
La familia es Arial (`--brand-sans`), que en macOS solo tiene 400 y 700. `app.css` usa
pesos 450, 500, 550, 600 y 650; por las reglas de selección de CSS, 550/600/650 se
dibujan como 700 y 450/500 como 400. Resultado: botones, etiquetas de campo, pestañas,
títulos de fila y de sección salen todos en negrita (visible en `03`, `04`, `07`), y la
diferencia entre título de página (24 px) y de sección (16 px) es la única jerarquía.
*Corrección:* §5.2.

**A3 · Espaciado sin escala y columnas que no alinean.**
Se usan 2, 3, 4, 6, 8, 10, 12, 14, 16, 18, 20, 28, 32 y 48 px sin regla. Cada componente
define su columna de etiqueta: 112 (`.row`), 180 (`.facts.wide`), 190 (`.adopt-row`),
90 (`.override-values`), 76 (`.findings li`). En `01` las etiquetas de «Providers»
empiezan en x=387 y las de «Configuración activa» en x=263. La columna de 112 px coloca
una insignia de estado («detectado», «inactivo», «todos») como primera lectura de cada
fila. *Corrección:* §5.1 y columna de etiqueta única.

**A4 · Botones sin jerarquía y estados engañosos.**
- Filas con 4–5 botones del mismo peso (`04`: Editar, Ver archivo de Claude Code, Ver
  archivo de Codex, Quitar; `07`: Activar, Editar, Duplicar, Exportar, Eliminar).
- Un botón primario deshabilitado («Guardado», «Crear», «Enviar») con `opacity: .55` en
  tema oscuro parece un botón claro activo (`03`, `07`, `09`).
- «Eliminar/Quitar» usan los colores de aviso (ámbar), no de peligro (`button.danger`).
- Dos primarios compitiendo en el mapa («Probar con Claude Code» y «Probar con Codex»,
  `06`).
*Corrección:* §5.4.

**A5 · Valores desalineados por un margen heredado.**
`button.text-button` lleva `margin-top: 8px`; dentro de `.facts` baja el valor respecto
a su etiqueta (`01`: «Biblioteca» y «Variables»). *Corrección:* quitar el margen al
componente y darlo el contenedor que lo necesite.

**A6 · Cajas dentro de cajas.**
El propio `app.css` declara «un único nivel de contenedor», pero el formulario de
subagente es una caja dentro de una sección (`05`), la cabecera del editor es una tarjeta
separada del contenido (`03`), y la tarjeta de propuesta va dentro del panel. Además, al
editar un subagente la fila original sigue visible debajo del formulario (`05`).
*Corrección:* secciones planas con divisores (§5.3); el formulario sustituye a la fila.

### Medio

- **M1 · Estados poco honestos o ambiguos.** «Perfiles» lista el perfil inactivo antes que
  el activo (`07`). La insignia «todos» del subagente no dice «todos los clientes» (`04`).
  En «Cambios», «Mostrar 14 sin cambios» es un enlace en negrita con el mismo peso que el
  contenido (`10`).
- **M2 · Mapa.** En tema oscuro el minimapa de React Flow es un rectángulo gris claro
  (`06`, esquina inferior derecha). La delegación no se dibuja (no hay arista hacia Codex
  ni estado de «delegación desactivada» visible). **Observación intermitente:** tras ir
  Resumen → Asistente → Editor → Mapa, los 7 nodos quedaron con `visibility: hidden`
  (lienzo vacío); tras recargar se dibujaron. No hay errores de consola. Necesita
  comprobación del principal: puede ser propio del navegador sin interfaz.
- **M3 · Rutas largas dominan las filas** (`01`, `10`, `11`): mostrar `~` para la carpeta
  personal y truncar por el centro, con la ruta completa copiable.
- **M4 · Pie de la barra lateral** («Perfil: Personal / v0.4.1») de poco valor; el perfil
  activo debería ser un selector visible en la barra superior.

## 3. Respuesta a las peticiones del usuario

| Petición | Respuesta en esta propuesta |
|---|---|
| «Padding y márgenes horrorosos» | Escala de 4 px, una columna de etiqueta, pesos 400/600, secciones planas (§5). |
| «Asistente siempre abierto o centra el contenido» | Ambas cosas: el contenido siempre se centra en el espacio libre y el asistente se puede **fijar** como columna; se recuerda la preferencia (§4.3). |
| Markdown sin renderizar | Reutilizar el renderizador de `FileBrowser` (§6). |
| Selector de modelo y esfuerzo; «heredado no me dice nada» | Lista real agrupada + valor resuelto y origen siempre visibles (§7). |
| Capa de interacción tipo tmux (Orca, herdr) | Modo «Trabajar»: sesiones, chat o terminal, subagentes en vivo, archivos al lado (§9). |
| Público técnico y no técnico | Textos en lenguaje llano, diagrama «¿Quién hace el trabajo?», estados con forma + texto (§7, §8). |

## 4. Marco y navegación

### 4.1 Dos capas en la barra superior

Barra superior fija de 48 px, en la superficie más oscura (`--theme-sunken`), con:

1. Marca.
2. Conmutador de capa **Configurar | Trabajar** (control segmentado). En «Trabajar» lleva
   un contador cuando alguna sesión espera respuesta.
3. **Selector de perfil activo** (sustituye al pie de la barra lateral y a los selectores
   duplicados de Perfiles y Editor como forma rápida de cambiar).
4. A la derecha, solo en Configurar: estado de validación («1 aviso»), botón
   **«Aplicar cambios (n)»** siempre visible cuando hay cambios pendientes (lleva a
   «Cambios»), y conmutador del asistente con su atajo (⌘J / Ctrl+J).

### 4.2 Configurar: de 11 a 5 entradas + Mantenimiento

| Grupo | Entrada nueva | Absorbe | Motivo |
|---|---|---|---|
| Ver | **Vista general** | Resumen + Mapa + Configuración efectiva | Pestañas «Mapa» (por defecto), «Detalle» (la lista actual de Configuración) y «Clientes» (providers detectados). «Probar con…» vive aquí. |
| Editar | **Perfiles** | Perfiles + Editor | Lista → abrir perfil = editor con migas «Perfiles / Personal». La política se muestra fijada arriba de la lista con su historial. |
| Editar | **Biblioteca** | — | Sin cambios de alcance. |
| Editar | **Variables** | — | Sin cambios de alcance. |
| Aplicar | **Cambios** | — | Además del botón global. |
| Mantenimiento (plegado) | Adopción, Inventario, Ajustes | — | Uso ocasional; no deben competir con la tarea diaria. |

«Abrir Claude Code/Codex en la terminal» (Mapa) pasa a ser «Nueva sesión» en Trabajar.

### 4.3 Dónde vive el asistente

- **Configurar:** columna acoplada a la derecha (380 px, redimensionable 340–520) con
  botón **Fijar**. Fijado: ocupa su columna y el contenido se recentra en el espacio
  restante. Sin fijar: hoja superpuesta con fondo oscurecido, foco dentro, `Esc` cierra y
  el foco vuelve al botón que lo abrió. La preferencia se guarda.
- Se fija automáticamente solo si queda espacio: **ancho de contenido restante ≥ 760 px**
  (ventana − navegación − asistente). Si no, se abre superpuesto aunque esté marcado como
  fijo.
- **Trabajar:** no hay asistente aparte; cada sesión ya es una conversación. El asistente
  de configuración puede abrirse con ⌘J encima, igual que en Configurar.
- Cabecera del panel: un solo botón de ocultar, más «Fijar» e «Historial». El contexto
  («Sobre: Personal») se muestra como texto con «cambiar»; si hay conversación, cambiar
  de perfil pide confirmación en línea en lugar de borrarla en silencio.

### 4.4 Comportamiento por ancho

| Ventana | Configurar | Trabajar |
|---|---|---|
| **2000 px** | Navegación 232 · contenido centrado (formulario 800 / lista 1040 / ancho 1360) · asistente fijado 380 | Sesiones 272 · conversación (mín. 420) · archivo abierto (mín. 360) · inspector 360 |
| **1440 px** | Navegación 232 · contenido ≈ 828 centrado · asistente fijado 380 (`m2`) | Sesiones 248 · conversación · inspector 360; el archivo abierto pasa a pestaña del inspector (`m5`) |
| **1280–1100 px** | Asistente superpuesto con fondo | Igual que 1440 con sesiones 248 |
| **< 960 px** | Navegación reducida a iconos con nombre accesible (64 px); asistente superpuesto hasta 420 px (`m3`) | — |
| **820 px** | Igual que < 960; los formularios pasan a una columna (etiqueta sobre control) | Una columna con selector «Sesiones / Conversación / Actividad»; sesiones e inspector como hojas (`m6`) |

## 5. Tokens propuestos

Los colores de `brand.css`/`theme.css` se **conservan** tal cual. Se añaden tokens de
espaciado, tipografía, radio, alturas y ancho, y se sustituyen los valores sueltos de
`app.css`.

### 5.1 Espaciado (base 4)

```css
--space-1: 4px;   /* icono↔texto, separación interna mínima */
--space-2: 8px;   /* entre controles de un mismo grupo, chips */
--space-3: 12px;  /* relleno de filas y de controles compuestos */
--space-4: 16px;  /* entre campos; relleno de paneles laterales */
--space-5: 24px;  /* entre columna de etiqueta y control; relleno de sección */
--space-6: 32px;  /* entre secciones; relleno de página (≥ 1280) */
--space-7: 48px;  /* final de página */
```

Reglas: dentro de un grupo, 8; entre campos, 16; entre secciones, 32 con divisor; relleno
de página 32 / 24 (< 1280) / 16 (< 960). Ningún valor de margen o relleno fuera de la
escala salvo 1–2 px de bordes y ajustes ópticos documentados.

### 5.2 Tipografía

```css
--type-caption: 12px/16px;   /* metadatos, contadores, ayudas cortas */
--type-detail:  13px/18px;   /* texto secundario, ayudas de campo, tablas densas */
--type-body:    14px/20px;   /* cuerpo, controles */
--type-label:   600 14px/20px; /* etiqueta de campo, título de fila */
--type-section: 600 15px/22px; /* título de sección */
--type-page:    600 20px/28px; /* título de página (antes 24px) */
--type-mono:    12.5px/18px; /* rutas, IDs, código */
```

- **Solo dos pesos:** 400 y 600. Los botones secundarios van en 500 (o 400 si se mantiene
  Arial); solo el primario va en 600.
- Prosa con medida máxima de 72 caracteres (`max-width: 72ch`).
- Monoespaciada solo para rutas, identificadores, código y diffs.
- **Decisión abierta D3:** cambiar `--brand-sans` a la fuente del sistema
  (`system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`).
  En macOS es SF Pro, con todos los pesos, sin descargas ni licencias nuevas. Si se
  mantiene Arial, los pesos deben ser 400 y 700 y usarse con mucha más moderación.

### 5.3 Superficies, radios y alturas

```css
--radius-control: 6px;  /* botones, campos, segmentados */
--radius-surface: 8px;  /* tarjetas de propuesta, nodos del mapa */
--radius-overlay: 10px; /* menús y hojas superpuestas */
--control-h: 32px; --control-h-sm: 28px;
--label-col: 200px;     /* única columna de etiqueta en filas, fichas y formularios */
--topbar-h: 48px; --nav-w: 232px; --nav-w-collapsed: 64px;
--dock-w: 380px; --sessions-w: 272px; --inspector-w: 360px;
```

- Página = secciones planas: título, ayuda opcional y filas separadas por divisores. Sin
  tarjeta por sección; las cajas quedan para elementos con identidad propia (propuesta del
  asistente, nodo del mapa, petición de permiso).
- La insignia de estado va **después** del título de la fila, no en una columna propia.

### 5.4 Ancho del contenido

```css
--content-form: 800px;  /* editor de perfil, formularios, ajustes */
--content-list: 1040px; /* perfiles, biblioteca, variables, cambios */
--content-wide: 1360px; /* mapa, tablas de inventario, diffs largos */
```

El contenedor se centra en el área disponible; el título de página y las pestañas se
alinean con él. Trabajar no usa contenedor: ocupa toda el área y centra solo la columna
de mensajes (máx. 760 px).

### 5.5 Botones

- Un **primario** por región (cabecera de página, pie de formulario, propuesta).
- **Secundario** con borde; **silencioso** sin borde para acciones terciarias.
- **Destructivo** con los colores `danger-*` (no `warning-*`), y siempre con confirmación
  en línea como hoy.
- **Deshabilitado:** sin relleno, borde discontinuo y texto atenuado; nunca un primario
  translúcido. Si no es evidente, explicar por qué («Sin cambios que guardar»).
- En filas: como máximo **una acción visible + menú «Más»** (Duplicar, Exportar,
  Eliminar…). «Ver archivos» de Claude Code y Codex se unen en un solo botón con selector.

## 6. Asistente

- Renderizar Markdown extrayendo `MarkdownPreview` de `FileBrowser.tsx` a un componente
  compartido (`Markdown` en `components.tsx`) con los mismos `components` (enlaces sin
  navegación, imágenes como texto, código con `CodeView`).
- Propuesta en dos niveles: primero un **resumen legible** generado a partir del diff
  estructurado («Añade el subagente security-reviewer · Claude Code · Sonnet»), con la
  insignia de validez; después «Ver el cambio en TOML (n líneas)» plegado. El resumen debe
  salir del núcleo comparando las dos capas (regla 3 de `AGENTS.md`), no de analizar texto
  en la interfaz.
- Acciones: «Aplicar al borrador» (primario si el perfil está abierto), «Guardar
  directamente…» (secundario, con la confirmación actual) y «Descartar» (silencioso).
- Historial de conversaciones por perfil (botón en la cabecera); no se pierden al cambiar
  de pantalla ni de perfil.

## 7. Selector de modelo y esfuerzo

### 7.1 Modelo: lista real, no texto libre

Botón con aspecto de campo que abre una lista (`role="listbox"`, navegable con flechas,
`Enter`, `Esc` y escritura para filtrar). Ver `m1`/`m2`.

1. **«No cambiar» / «Heredar»** primero, con el valor real entre paréntesis:
   - Orquestador: «No cambiar · se queda Sonnet (leído de la configuración de Claude Code)».
   - Subagente en Claude Code: «Heredar · Opus (del agente principal de este perfil)».
   - Subagente en Codex: «Heredar · gpt-6 (configuración de Codex)», según la regla actual
     del formulario («Vacío: usa el modelo configurado en Codex»).
2. **Modelos del cliente:** en Claude Code, los alias `opus`, `sonnet` y `haiku` con una
   línea en lenguaje llano (decisión D9 sobre esos textos).
3. **Usados en tu equipo:** lo que ya devuelve `api.suggestedModels()`, con su origen
   («Aparece en la política «Acme»»).
4. **«Otro identificador…»** abre un campo de texto para un ID completo (se conserva la
   libertad actual).

Cerrado, el campo muestra el **valor efectivo** y su origen en gris: «Opus · fijado en
este perfil» o «Heredar · Opus — del agente principal». Bajo el orquestador, una línea
«Lo heredan: ui-designer en Claude Code».

### 7.2 Esfuerzo: control segmentado

`Heredar · medio | Bajo | Medio | Alto | Muy alto | Máximo`, con la opción heredada
mostrando el valor resuelto. Debajo: «Valor real: **medio** ← configuración actual de
Claude Code · ver de dónde sale». Si Reins no puede saberlo: «Valor real: el
predeterminado de Codex · Reins no encontró un esfuerzo en `~/.codex/config.toml`».
Ayuda de una línea: «Cuánto piensa antes de responder: más esfuerzo es más lento y
consume más cuota». Bajo 960 px, si no cabe, se convierte en lista desplegable.

### 7.3 Cadena de herencia y datos que faltan

«Ver de dónde sale» despliega la cadena, del más concreto al más general, marcando el
que gana: **Subagente → Perfil (orquestador) → Política corporativa → Configuración del
cliente → Predeterminado del cliente (desconocido)**. Respeta la precedencia de
`docs/spec/03-capas-precedencia.md`.

Datos disponibles hoy en `types.ts`: `Effective.orchestrator` (con capa de origen),
`Effective.delegation_enabled`, `Effective.claude_to_codex` y, por cliente,
`Inventory.model` y `Inventory.delegation_enabled`. **Faltan** (para el principal):

- el **esfuerzo** actual configurado en cada cliente;
- una resolución por pieza en el núcleo (por ejemplo, valor + origen para modelo y
  esfuerzo de cada subagente y cliente), para no duplicar reglas en la interfaz;
- si está instalado el plugin que permite a Claude Code delegar en Codex.

Sin esos datos, la interfaz muestra «desconocido», nunca un valor inventado.

## 8. Indicadores de delegación

En la pestaña General, una sección **«¿Quién hace el trabajo?»** con un diagrama de tres
nodos (ver `m1`): *Agente principal (cliente · modelo)* → *Subagentes (n)* → *Codex como
ayudante*. Las conexiones desactivadas se dibujan discontinuas y el nodo, con borde
discontinuo y texto «Desactivado».

Controles en lenguaje llano, como segmentados de tres estados:

| Ajuste | Opciones | Texto de ayuda |
|---|---|---|
| Puede delegar en subagentes | Sí · No · No cambiar (ahora: sí) | «Si lo desactivas, el agente principal hace todo él mismo aunque haya subagentes.» |
| Claude Code puede pasar tareas a Codex | Sí · No · No cambiar | «Necesita el plugin oficial de Codex para Claude Code.» + chip «plugin detectado / no detectado». |

El mismo indicador corto se reutiliza en la lista de perfiles, el mapa y las sesiones:
chip con forma y texto — «Delega», «No delega», «Delega en Codex». El color nunca es el
único portador del significado.

## 9. Capa «Trabajar»

### 9.1 Modelo

Una **sesión** = cliente (Claude Code o Codex) + carpeta de proyecto + perfil + modo
(chat o terminal) + estado, con worktree opcional. Inspirado en herdr (estado de cada
agente de un vistazo) y Orca (varios agentes en worktrees y comparar resultados).

Estados, cada uno con forma + texto (`m4`):

| Estado | Forma | Orden en la lista |
|---|---|---|
| Necesita tu respuesta (permiso o pregunta) | rombo ámbar | primero, grupo propio |
| Trabajando (n subagentes) | círculo hueco | segundo |
| Inactiva / en pausa | cuadrado hueco | recientes |
| Terminada | círculo relleno | recientes |
| Se detuvo con error | cuadrado relleno | recientes |

### 9.2 Zonas

1. **Sesiones** (izquierda): «Nueva sesión» (⌘N), grupos por estado, nombre, cliente ·
   modelo · proyecto › rama, tiempo. Pie con «Comparar 2…».
2. **Conversación** (centro): cabecera con nombre, cliente, modelo, carpeta y worktree;
   pestañas **Chat | Terminal | Cambios**. En Chat: mensajes con Markdown, herramientas
   como filas compactas plegables («Leyó src/views/Login.tsx · 0,4 s»), cada delegación
   como bloque enlazado al inspector, y **peticiones de permiso en línea** con «Permitir
   una vez», «Permitir siempre en esta sesión» y «Denegar». Composición abajo con el modo
   de permisos visible.
3. **Archivo abierto** (≥ 1600 px): pestañas de archivos con marca de modificado y líneas
   añadidas resaltadas, reutilizando `CodeView` y `DiffView`.
4. **Inspector** (derecha): pestañas **Actividad | Archivos**. Actividad = árbol en vivo
   *agente principal → subagentes*, con cliente · modelo · esfuerzo, estado, tiempo y
   acción actual. Archivos = árbol de la carpeta de la sesión con los archivos tocados
   marcados (M/A) usando el explorador de `FileBrowser`.

### 9.3 Cambiar de sesión

Clic en la lista; ⌘1…⌘9 para las nueve primeras; Ctrl+Tab para alternar con la última; el
contador del conmutador «Trabajar» indica cuántas esperan respuesta. Cambiar de sesión no
detiene ninguna: siguen en segundo plano.

### 9.4 Fases sugeridas

| Fase | Contenido | Dependencias |
|---|---|---|
| F1 | Marco nuevo, tokens, navegación agrupada, asistente fijable con Markdown, selector de modelo/esfuerzo y delegación | Datos de herencia del núcleo (§7.3) |
| F2 | Trabajar con sesiones de chat de Claude Code (`stream-json`, `--resume`), inspector de subagentes, archivos en solo lectura | Proceso por sesión en el backend |
| F3 | Pestaña Terminal (xterm.js + portable-pty), sesiones de Codex, worktrees y «Comparar 2» | Nuevas dependencias; `app-server` de Codex es experimental |

Mientras Codex no tenga una vía estable, sus sesiones solo ofrecen Terminal y el
inspector lo dice («Vista detallada no disponible para Codex todavía»), sin simular
eventos.

### 9.5 Preguntas técnicas para el principal

- Chat y Terminal sobre la **misma** conversación: ¿se puede alternar con `--resume` sin
  ejecutar dos procesos a la vez? La propuesta asume que la pestaña Terminal «toma el
  control» y el chat pasa a solo lectura mientras tanto.
- Cómo llegan las **peticiones de permiso** en modo `stream-json` (y si exigen una
  herramienta de permisos propia). La UI de permiso en línea depende de ello.
- Qué eventos identifican el inicio, la acción actual y el final de cada subagente.

## 10. Mapa de componentes (reutilizar → componer → extender → crear)

| Elemento | Fuente actual | Uso propuesto | Hueco / extensión mínima |
|---|---|---|---|
| Marco | `App.tsx` (`.shell`, `.sidebar`, `.page-head`) | Barra superior + navegación agrupada + área centrada + columna acoplada | **Extender:** extraer `AppShell` con zonas `top`, `nav`, `main`, `dock`; el contenedor centrado sustituye a `.main { max-width }` |
| Sección | `Section` (`components.tsx`) | Secciones planas | **Extender:** prop `variant="plain"` (sin borde, divisor inferior) y `help` opcional |
| Pestañas | `Tabs` | Editor, Vista general, Chat/Terminal/Cambios, inspector | Reutilizar |
| Segmentado | CSS `.segmented` (filtro del mapa) | Capa, esfuerzo, delegación, selector estrecho | **Extender:** componente `Segmented` con `role="radiogroup"` y flechas |
| Lista desplegable | `SelectField` | Ajustes simples | Reutilizar; corregir `hint` sin `aria-describedby` |
| Selector de modelo | `TextField` con `suggestions` | — | **Crear:** `ModelPicker` (listbox agrupado + «Otro identificador…» que monta `TextField`) |
| Esfuerzo | `SelectField` con `EFFORTS` | `EffortPicker` = `Segmented` + línea de valor resuelto | Componer |
| Valor resuelto | — | «Valor real: X ← origen» | **Crear:** `ResolvedValue` (texto + cadena plegable) |
| Insignias | `Badge`, `OriginBadge` | Estados, delegación, origen | **Extender:** hueco para icono/forma (estado de sesión) |
| Menú «Más» | — | Acciones secundarias de fila | **Crear:** `Menu` (botón + lista, foco y `Esc`) |
| Avisos, carga, vacío | `Alert`, `Busy`, `Empty` | Igual | Reutilizar |
| Confirmación | CSS `.confirm` | Cambio de perfil en el asistente, destructivos | Reutilizar |
| Diff | `DiffView` | Propuesta, Cambios, archivo abierto | Reutilizar |
| Markdown | `MarkdownPreview` en `FileBrowser.tsx` | Asistente, chat | **Extraer** a `components.tsx` |
| Explorador / código | `FileBrowser`, `CodeView` | Inspector «Archivos», archivo abierto | Reutilizar; añadir marcas M/A |
| Selector de agente | `AgentPicker` | Nueva sesión | Reutilizar |
| Diagrama de delegación | Nodos `.map-card` del mapa | «¿Quién hace el trabajo?» | Componer con CSS simple (sin React Flow) |
| Sesiones, conversación, actividad, terminal | — | Capa Trabajar | **Crear:** `SessionList`, `Conversation`, `ActivityTree`, `TerminalPane`, `SplitPane` |
| Iconos | No hay juego de iconos | Navegación reducida, herramientas | Decisión D4 |

## 11. Criterios de aceptación

1. A 2000, 1440 y 1280 px, con y sin asistente fijado, el contenedor de contenido queda
   centrado en su área (diferencia de márgenes ≤ 1 px) y no hay huecos > 32 px entre el
   contenido y el asistente salvo el margen de página.
2. El asistente solo se fija si quedan ≥ 760 px de contenido; si no, se abre superpuesto
   con fondo, foco dentro, `Esc` cierra y el foco vuelve al botón.
3. Una respuesta de prueba con `**negrita**`, lista y bloque de código se ve renderizada
   (sin asteriscos ni almohadillas literales).
4. Cada campo de modelo y esfuerzo muestra, sin abrirlo, el valor efectivo y su origen; los
   valores que Reins no conoce dicen «desconocido».
5. El selector de modelo funciona solo con teclado (abrir, recorrer, elegir, cerrar).
6. En los estilos calculados solo aparecen pesos 400 y 600 (o 400/700 si se mantiene
   Arial), y los rellenos/márgenes de `app.css` salen de la escala.
7. Ninguna fila muestra más de una acción visible además del menú «Más».
8. Un primario deshabilitado no es distinguible de un secundario deshabilitado y no parece
   activo en ningún tema.
9. Con cambios pendientes, el botón «Aplicar cambios (n)» está visible en todas las
   pantallas de Configurar.
10. A 820 px todas las secciones son alcanzables sin desplazamiento horizontal.
11. En Trabajar, una sesión que pide permiso aparece primera, con estado legible sin color,
    y el conmutador muestra el contador.

Estos criterios requieren evidencia en navegador (y en Tauri para tipografía) del
principal o de un recorrido delegado; esta propuesta no los ha ejecutado.

## 12. Decisiones que necesitan aprobación del usuario

| ID | Decisión | Recomendación |
|---|---|---|
| D1 | Dos capas (Configurar/Trabajar) y reagrupar la navegación: Vista general (Resumen+Mapa+Configuración), Perfiles (con Editor), Mantenimiento plegado | Aprobar |
| D2 | Asistente fijado por defecto cuando cabe (≥ 760 px de contenido) | Aprobar; contenido siempre centrado en cualquier caso |
| D3 | Fuente del sistema en lugar de Arial (se separa de la familia de NearProd) | Aprobar; alternativa: Arial con 400/700 |
| D4 | Juego de iconos: dependencia ligera (p. ej. `lucide-react`, licencia ISC) o unos pocos SVG propios | SVG propios en F1; decidir la dependencia en F2 |
| D5 | Alcance de F2: chat de Claude Code primero; Codex solo en terminal hasta que `app-server` sea estable | Aprobar |
| D6 | Archivos en Trabajar: solo lectura en F2 o editor completo (nueva dependencia, conflictos con escrituras del agente) | Solo lectura en F2 |
| D7 | Que Reins cree worktrees de git en los proyectos del usuario (nuevo ámbito de escritura) | Decidir antes de F3 |
| D8 | Notificaciones del sistema cuando una sesión pide permiso | Recomendable; requiere plugin de Tauri |
| D9 | Descripciones de los modelos en la lista («El más capaz…») o solo nombres | Validar textos o mostrar solo nombres |

## 13. Riesgos y pendientes

- La herencia del esfuerzo depende de datos que el núcleo aún no expone; mientras tanto la
  interfaz dirá «desconocido».
- La capa Trabajar multiplica procesos y estados; requiere especificación en `docs/spec/`
  antes del código (regla 2 de `AGENTS.md`).
- El comportamiento intermitente del mapa (M2) está sin confirmar.
- Las maquetas usan `system-ui`; su aspecto con Arial será distinto (D3).
