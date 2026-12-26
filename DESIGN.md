# DESIGN.md · Contrato de diseño de Reins («Lienzo»)

> Contrato aprobado y publicado el 2026-12-01. Estructura, pantallas, estados, componentes y
> criterios de aceptación:
> [`docs/design/proposals/2026-12-01-shape-lienzo.md`](docs/design/proposals/2026-12-01-shape-lienzo.md).

## Estado y autoridad

- Estado: **aprobado**.
- Revisión: `lienzo-1` (2026-12-01).
- Raíz y alcance: `reins/` · aplicación de escritorio `app/` (React 19 + TypeScript dentro de
  Tauri 2; macOS y Linux). Todas las superficies.
- Aprobación: dirección «camino A · Lienzo» elegida por el usuario el 2026-12-01 («me encantó la
  opción A, creería que esa es la decisión final»; «sí a todo» sobre las preguntas abiertas),
  registrada en `docs/design/proposals/2026-12-01-explorar-rediseno-reins-r2.md`. El usuario
  delegó en el principal las decisiones abiertas del shape y se tomaron las recomendadas (ver
  «Decisiones»).
- Estándares aplicables: ninguno corporativo de marca (producto personal y de código abierto). Se
  aplica WCAG 2.2 AA como objetivo de accesibilidad.
- Sustituye: el contrato del 2026-11-29 (decisiones D1–D10 de
  `2026-11-revision-interfaz.md`, familia visual NearProd). Se conservan de él las reglas marcadas
  «se conserva» abajo.
- Referencia visual y de comportamiento: `docs/design/proposals/2026-12-01-maqueta-rediseno-reins-r2-A.html`.
- Evidencia de la UI actual: `app/src/App.tsx`, `app/src/components.tsx`, `app/src/pickers.tsx`,
  `app/src/views/*.tsx`, `app/src/styles/{brand,theme,app}.css`.

## Objetivo y contexto

Reins es el entorno de configuración personal y corporativo de los harnesses de Claude Code y
Codex: ver cómo está montado (política + perfil), entenderlo y cambiarlo, casi siempre con un
asistente, sin que skills, hooks, plugins e instrucciones se pisen. Público: el usuario, su equipo
y otras personas técnicas. Detalle funcional en `README.md` y `docs/spec/`. No hay capa
«Trabajar» ni sesiones.

## Dirección de diseño

| Dimensión | Decisión | Razón/límite |
|---|---|---|
| Sistema base | Catálogo propio de Reins (componentes de `app/src`), sin librería de UI | Se reutilizan `Badge`, `Alert`, `Section`, `DiffView`, `Tabs`, `TextField`, `SelectField`, `Menu`, `Segmented`, `Resolved`, `CodeView`, `Markdown`, `Thumbnails` |
| Estética | Gris lunar casi neutro con un acento bronce; grotesca firme y algo ancha (Mona Sans); monoespaciada solo para rutas y contenido (Geist Mono). El propio grafo del harness es la imagen | Sin degradados, brillos, desenfoque decorativo ni el aspecto de React Flow (tarjetas grises con asas y controles por defecto) |
| Densidad y jerarquía | Baja en la entrada: una pregunta por pantalla, una acción primaria, un foco, ≤ 7 grupos. Detalle a demanda (Inspector, Capas, «¿De dónde sale?», «Ver análisis») | El usuario rechazó la saturación de la ronda 1. Las hojas de gestión pueden ser más densas, con secciones planas |
| Composición | Lienzo a pantalla completa; barra superior de 48 px fundida con el lienzo; barra del asistente flotante abajo; paneles que entran y salen; hojas modales para la gestión | Como mucho un panel no modal abierto a la vez |
| Superficies y profundidad | Opacas. Elevación por papel (tabla abajo). Solo flota lo que se superpone | Sin cristal ni desenfoque (S05). Nodos sin sombra |
| Movimiento | Acompaña cambios que ya ocurrieron: paneles, despliegue de grupos, llegada de la propuesta y un momento propio, «el nodo confirma» | Nada en bucle; rama completa de movimiento reducido |

### Aplicación por superficie

- **Lienzo (operar):** densidad mínima, un marcador por nodo, etiquetas de arista a demanda.
- **Paneles (operar y leer):** texto 13 px, filas con divisores, una primaria por panel.
- **Hojas de gestión (operar):** alojan las vistas existentes con secciones planas; título 16 px;
  una primaria en el pie o en la sección que la necesita.
- **Código y diferencias (leer):** monoespaciada, números de línea, margen de capa a demanda.

## Color y tokens

Archivo propuesto: `app/src/styles/tokens.css`, que sustituye a `brand.css` y `theme.css`. Los
alias antiguos (`--text`, `--panel`, `--primary`, `--line`…) se mapean a los nuevos en un bloque
de compatibilidad durante la migración y se eliminan al terminar. Tema: atributo `data-theme`
(`dark` | `light`) en `:root`, con `prefers-color-scheme` como respaldo cuando no hay atributo
(mecanismo ya usado en `brand.css`). Preferencia `reins.theme` = `system` | `light` | `dark`.

### Roles y valores

El oscuro es el aprobado en la maqueta A (con tres ajustes de contraste marcados ★). El claro es
su equivalente nuevo, pendiente de aprobación.

| Token | Oscuro | Claro | Uso |
|---|---|---|---|
| `--bg` | `#111111` | `#f5f5f4` | Lienzo, barra superior, fondo de campos |
| `--surface` | `#1c1c1c` | `#ffffff` | Nodos (perfil), barra del asistente, paneles, menús, hojas |
| `--surface-2` | `#242424` | `#ebebea` | Nodos de la política con Capas, filas activas, `hover` de botones, mensajes del usuario |
| `--code-bg` | `#151515` | `#fafaf9` | Bloques de código y diferencias |
| `--line` | `#2e2e2e` | `#e2e2e0` | Separadores, borde de paneles y menús |
| `--node-border` | `#2b2b2b` | `#d9d9d7` | Contorno de nodo (excepción E2) |
| `--node-border-hover` | `#404040` | `#bdbdbb` | Contorno de nodo al pasar el puntero |
| `--edge` | `#4a4a4a` | `#a8a8a6` | Aristas en reposo (aprobado; excepción E1) |
| `--edge-hot` | `#9a9a9a` | `#5e5e5e` | Aristas del nodo con puntero, foco o selección |
| `--control-border` ★ | `#707070` | `#8a8a88` | Borde de campos, conmutadores apagados, primario deshabilitado |
| `--ink` | `#f2f2f2` | `#161616` | Texto |
| `--muted` | `#8f8f8f` | `#5e5e5e` | Texto secundario, números de línea ★ |
| `--accent` | `#a08672` | `#7a604f` | Botón primario, anillo de foco y selección, borde de propuesta, texto «Propuesta» |
| `--accent-hover` | `#b29a87` | `#654f40` | `hover` del primario |
| `--accent-ink` | `#111111` | `#ffffff` | Texto sobre el acento |
| `--accent-tint` | `rgb(160 134 114 / .14)` | `rgb(122 96 79 / .10)` | Opción elegida en grupos de decisión |
| `--err` | `#dc6868` | `#b3392f` | Error de validación, error al aplicar, líneas quitadas |
| `--ok` | `#39c671` | `#1d7343` | Verificado, relevo de confirmación, líneas añadidas |
| `--warn` | `#e69419` | `#975a00` | Conflicto, deriva, falta variable, no cargado; arista de conflicto |
| `--info` | `#5c8dd6` | `#2f5fa8` | Información neutra (poco uso) |
| `--warn-tint` / `--warn-line` | `rgb(230 148 25 / .08)` / `/.30` | `rgb(151 90 0 / .08)` / `/.35` | Notas de aviso (texto en `--ink`) |
| `--err-tint` / `--err-line` | `rgb(220 104 104 / .08)` / `/.35` | `rgb(179 57 47 / .07)` / `/.35` | Notas de error |
| `--add-bg` / `--del-bg` | `rgb(57 198 113 / .10)` / `rgb(220 104 104 / .09)` | `rgb(29 115 67 / .10)` / `rgb(179 57 47 / .09)` | Fondos de líneas de diferencia (siempre con signo + / −) |
| `--grid-dot` | `rgb(242 242 242 / .06)` | `rgb(22 22 22 / .07)` | Rejilla de puntos del lienzo, cada 24 px |
| `--backdrop` | `rgb(0 0 0 / .55)` | `rgb(0 0 0 / .28)` | Fondo de hojas modales |
| `--shadow-float` | `0 12px 40px rgb(0 0 0 / .5)` | `0 10px 32px rgb(0 0 0 / .12)` | Todo lo que flota (siempre con borde `--line`) |
| `--layer-policy` / `--layer-profile` / `--layer-reins` | `#d6d6d6` / `#6e6e6e` / `#3d3d3d` | `#3a3a3a` / `#8a8a88` / `#d0d0d0` | Margen de 4 px por línea con Capas; siempre con el nombre de la capa escrito. Ajeno: borde punteado `--muted` |

Las capas (Política, Perfil, Reins, Ajeno) **nunca** usan colores de estado; se distinguen por
luminosidad del relleno y siempre con su nombre escrito.

### Contraste comprobado

Cálculo WCAG 2.x con los valores de la tabla (script local, 2026-12-01). Fondos: `bg`, `surface`,
`surface-2`, `code-bg`.

| Par | Oscuro | Claro | Umbral |
|---|---|---|---|
| `ink` | 16,9 · 15,2 · 13,9 · 16,3 | 16,6 · 18,1 · 15,2 · 17,3 | 4,5 |
| `muted` | 5,8 · 5,3 · 4,8 · 5,7 | 5,9 · 6,5 · 5,4 · 6,2 | 4,5 |
| `accent` (texto y borde) | 5,5 · 5,0 · 4,5 · 5,4 | 5,3 · 5,8 · 4,9 · 5,6 | 4,5 |
| `accent-ink` sobre `accent` | 5,5 | 5,8 | 4,5 |
| `err` | 5,6 · 5,1 · 4,6 · 5,4 | 5,4 · 5,9 · 5,0 · 5,7 | 4,5 |
| `ok` | 8,5 · 7,7 · 7,0 · 8,3 | 5,4 · 5,9 · 4,9 · 5,6 | 4,5 |
| `warn` | 7,8 · 7,0 · 6,4 · 7,5 | 5,1 · 5,6 · 4,7 · 5,3 | 4,5 |
| `info` | 5,6 · 5,1 · 4,6 · 5,4 | 5,8 · 6,3 · 5,3 · 6,1 | 4,5 |
| `control-border` | 3,8 · 3,4 · 3,1 | 3,2 · 3,5 · 2,9 (no usar campos sobre `surface-2` en claro) | 3 |
| `edge-hot` | 6,7 · 6,1 · 5,5 | 5,9 · 6,5 · 5,4 | 3 |
| `edge` (E1) | 2,1 · 1,9 · 1,8 | 2,2 · 2,4 · 2,0 | excepción |
| `node-border` (E2) | 1,3 · 1,2 · 1,1 | 1,3 · 1,4 · 1,2 | excepción |
| `ink` sobre nota de aviso | 14,1 | 15,5 | 4,5 |

`surface-2` con `muted` o estados queda justo por encima de 4,5 en oscuro: no bajar más esos
valores ni usar texto de 11 px sobre él. Pendiente: comprobar los colores **computados** en la
aplicación (criterio `contrast`).

## Tipografía e iconografía

| Papel | Familia | Tamaño / interlínea | Peso |
|---|---|---|---|
| Texto base, nombres de nodo | Mona Sans | 14 / 1,45 | 400; nombres 600 |
| Texto de panel, controles, filas | Mona Sans | 13 / 1,45 | 400; primario 600 |
| Secundario, metas, etiquetas de arista | Mona Sans | 12 / 1,35 | 400 |
| Títulos de panel y de hoja | Mona Sans | 16 / 1,35 | 600 |
| Rutas, código, diferencias, órdenes | Geist Mono | 12,5 / 1,6 | 400 |
| Teclas (`kbd`) | Geist Mono | 11 / 1 | 400 |

- Sin títulos de pantalla grandes: el lienzo es el título. No se usa 20 px en esta versión.
- Pilas: `--sans: "Mona Sans", "Helvetica Neue", Helvetica, Arial, system-ui, sans-serif;` y
  `--mono: "Geist Mono", ui-monospace, "SF Mono", Menlo, monospace;` (las de la maqueta).
- Nombres largos de nodo: con más de 18 caracteres, `font-stretch: 88%` (eje `wdth`) y, si aún no
  caben, elipsis; el nombre completo va en el nombre accesible y en el Inspector.
- Espaciado entre letras: `-0.01em` solo en la palabra «Reins» de la barra; nunca por debajo de
  `-0.04em`.
- Cifras tabulares (`font-variant-numeric: tabular-nums`) en el porcentaje de zoom y los tiempos.
- Longitud de línea: ≤ 72ch en Markdown renderizado.

**Empaquetado de fuentes (pendiente de implementar).** Mona Sans (GitHub) y Geist Mono (Vercel) se
publican con la SIL Open Font License 1.1: se pueden empaquetar con la licencia al lado. Proceso:

1. Descargar los archivos variables WOFF2 de las publicaciones oficiales (`github/mona-sans`,
   `vercel/geist-font`), anotar versión y suma SHA-256 en un `README` junto a ellos.
2. Guardarlos en `app/src/assets/fonts/` con `OFL.txt` de cada familia.
3. Declarar `@font-face` en `tokens.css` con `src: url("../assets/fonts/….woff2") format("woff2")`,
   `font-weight` y `font-stretch` con los rangos reales del archivo, y `font-display: swap`.
4. Vite los sirve desde el mismo origen: compatibles con la CSP `default-src 'self'` sin cambios.
5. Solo latín si hay subconjunto oficial; presupuesto orientativo ≤ 400 KB en total.

No se añade ninguna dependencia npm. Si un archivo no tiene eje `wdth`, se omite el estrechamiento.

**Iconos.** Sin librería (se conserva D4). Sprite SVG propio de 12 × 12 (trazo 1,3–1,5 px,
`currentColor`): `tri`, `rhomb`, `ring`, `lock`, `key`, `error`, `check`, `x`, `chev`; 16 × 16:
`dots`, `gear`. Los iconos de estado acompañan siempre a su texto.

## Estructura compartida y catálogo

**Marco:** barra superior (48 px, fondo `--bg`, sin borde): a la izquierda «Reins» y el menú de
perfil; en el centro el filtro de cliente; a la derecha «Avisos» (solo si hace falta), «Aplicar n
cambios» (solo con cambios guardados sin aplicar) y «⋯». Debajo, el lienzo. Abajo, centrada, la
barra del asistente (640 × 52 px, a 24 px del borde). Abajo a la derecha, zoom y «Ver como lista».

| Necesidad | Componente existente y ruta | Variantes/estados | Vacío o cambio |
|---|---|---|---|
| Botón | `button`, `button.primary`, `button.danger`, `.link-button` (`styles/app.css`) | Primario 32 px; línea; silencioso; icono 32 × 32; enlace subrayado | Añadir variante `line` y `icon`; restilar con los tokens nuevos |
| Menú | `Menu` (`pickers.tsx`) | Elementos, radio, casilla, separador, cabecera, atajo | Extender (flechas, separadores, colocación) |
| Segmentado | `Segmented` (`pickers.tsx`) | Filtro de cliente, agente, apariencia | Variante `toolbar` |
| Campos | `TextField`, `SelectField` (`components.tsx`) | Error y ayuda con `aria-describedby` | Restilar |
| Pestañas | `Tabs` (`components.tsx`) | Hojas Historial, Clientes y avisos y Biblioteca | Restilar |
| Diferencias | `DiffView` (`components.tsx`) | Plegado de contexto | Restilar con `--add-bg`/`--del-bg` |
| Código | `CodeView` (`markdown.tsx`) | Números de línea | Extender con capas y marcas por línea |
| Origen de un valor | `Resolved`, `ChainStep` (`pickers.tsx`) | «¿De dónde sale?» | Componer en `OriginChain` |
| Avisos en hojas | `Alert`, `Badge`, `Findings`, `Empty` (`components.tsx`) | Tonos | Restilar |
| Progreso | `Busy` (`components.tsx`) | — | Quitar el indicador giratorio; tiempo transcurrido en texto tras 2 s |
| Nuevo | `Canvas`, `GraphNode`, `GraphEdge`, `EdgeLabel`, `ConflictLabel`, `PieceView` (sustituye a `Inspector`), `CodeEditor` (`.lz-editor`), `AssistantBar`, `ProposalCard`, `ApplyPanel`, `FilesDrawer`, `Sheet`, `RulesSheet`, `CommandMenu`, `StateMark`, `Icon`, … | Ver inventario en el shape (§7) | Familias nuevas aprobadas con la dirección A, salvo `CommandMenu` (pendiente) |

## Espaciado, composición y adaptación

| Grupo | Valores |
|---|---|
| Espaciado (base 4) | 4 · 8 · 12 · 16 · 24 · 32 (se conserva la base) |
| Rejilla del lienzo | Ajuste de nodos a 8 px; puntos cada 24 px (escalan con el zoom) |
| Radios por papel | Nodo 10 · nodo hijo 8 · control 8 · menú, globo y etiqueta larga 10 · panel, barra del asistente y hoja 14 · píldora y ficha 999 · `kbd` 5 |
| Alturas | Barra superior 48 · control 32 · control del segmentado 28 · barra del asistente 52 (44 en estrecho) · fila de lista 40 · fila de aplicar ≥ 44 |
| Paneles | Vista de pieza 640 px (≥ 1280) y 560 px (1100–1279) a la derecha, alto completo, pantalla completa a demanda y por defecto por debajo de 1100 px (`docs/spec/20-vista-pieza.md`) · Aplicar 400 px a la derecha (12 px del borde, 60 px de arriba) · asistente 560 × 520 abajo a la derecha · cajón 55 % del alto · hojas 640 / 880 / 960 px, alto ≤ 86 % |
| Tamaños de nodo | Principal 232 × 68 · instrucciones 200 × 52 · subagente 184 × 56 · MCP, grupo y plugin 168 × 52 · hijo 148 × 44 |
| Zoom | 50–200 %; encuadre inicial ≤ 100 %, centrado entre la barra superior y la del asistente |

**Ventana estrecha (< 1100 px):** la vista de pieza se abre en pantalla completa («Ver en el lienzo» la reduce a la hoja inferior); Aplicar y asistente pasan a hoja inferior a todo el
ancho (12 px de margen, alto `min(50 %, 420 px)`); la barra del asistente se reduce a «Asistente
⌘K»; en la propuesta va primero lo que bloquea. **< 960 px:** «Avisos» queda en icono + número.
**< 720 px** (ventana mínima con la interfaz al 125 % o más): el filtro de clientes baja a una segunda
línea, el lienzo reserva ese sitio y la barra del asistente se aparta del zoom.
Ventana mínima 860 × 560 (`tauri.conf.json`). Tamaños de comprobación: 1440 × 900, 1180 × 780,
1024 × 768 y 860 × 560. Las rutas largas usan `overflow-wrap:anywhere`; los nombres de nodo,
estrechamiento + elipsis.

## Elevación por papel

| Nivel | Qué | Tratamiento |
|---|---|---|
| 0 | Lienzo, barra superior | Sin borde ni sombra; la barra comparte `--bg` |
| 1 | Nodos | Relleno `--surface` + `--node-border`; sin sombra |
| 2 | Barra del asistente, paneles, cajón, menús, globos, aviso breve | `--surface` + borde `--line` + `--shadow-float` |
| 3 | Hojas modales | Nivel 2 + `--backdrop` |

## Estados e interacción

Vocabulario de estados de nodo (forma + texto; prioridad, un marcador por nodo): Error (círculo
con aspa, `--err`) › Cambió fuera de Reins o Ya existe fuera de Reins (rombo) › Conflicto (triángulo) › Falta una variable
(llave) › No cargado (círculo hueco), todos en `--warn` › En cuarentena (candado, `--muted`).
Propuesta: borde discontinuo `--accent` + «Propuesta · Pn». Ajeno: borde punteado `--muted`,
fondo transparente, «No gestionado». Al día: sin marca. Tabla completa por superficie en el shape
(§4).

Problemas (spec 24): una acción por fila y las demás en «⋯»; el círculo con aspa se reserva para los
errores y los avisos usan el triángulo. Verbos fijos: «Resolver», «Diagnosticar» o «Pedir ayuda al
asistente», y «… con agente» para los informes. Tras guardar: «Resuelto», «Falta aplicar», «Falta
volver a probar» o «Sigue pendiente».

| Flujo/componente | Estado | Comportamiento | Evidencia requerida |
|---|---|---|---|
| Nodo | Puntero o foco | Sus aristas a `--edge-hot`, el resto al 30 %; etiquetas de sus aristas visibles (salvo en el Agente principal) | Captura |
| Nodo | Seleccionado | Anillo `0 0 0 2px --bg, 0 0 0 4px --accent`; vista de pieza abierta; sus aristas en `--edge-hot` y sus etiquetas visibles mientras siga abierta; el lienzo se desplaza para dejarlo visible | Captura |
| Vista de pieza | Cambió mientras editabas | `lz-note err` sobre el pie: «Ver las dos versiones», «Recargar y perder mis cambios», «Guardar encima». No es un marcador de nodo | Captura |
| Nodo | Arrastre | Sigue al puntero 1:1, etiquetas ocultas; al soltar, ajuste a 8 px y posición guardada por perfil | Interacción |
| Primario | Deshabilitado | Sin relleno, borde discontinuo `--control-border`, texto `--muted`, `aria-describedby` al motivo (se conserva la regla) | Inspección |
| Propuesta | Llega | Grupos afectados se despliegan; piezas propuestas y aristas de conflicto aparecen; lo que no toca la propuesta baja al 30 % mientras el asistente está abierto | Recorrido |
| Aplicar | Hecho | Nodos afectados: borde de discontinuo a continuo + relevo de `--ok` | Recorrido |
| Hojas y paneles | Abrir/cerrar | Foco al título; `Esc` cierra y devuelve el foco | Interacción |

## Movimiento

Principios: las acciones y los estados cambian **al instante**; el movimiento solo acompaña. Se
animan solo `transform`/`translate`/`scale`, `opacity`, `clip-path` y `stroke-dashoffset`. Nunca
`transition: all`, colores de relleno, tamaños ni bordes. Nada en bucle, ningún pulso permanente.
Sin View Transitions en esta versión.

| Token | Valor |
|---|---|
| `--t-fast` | 120 ms (respuesta al puntero, menús) |
| `--t-base` | 220 ms (paneles, hojas, avisos breves) |
| `--t-slow` | 360 ms (encuadres, «Ordenar») |
| `--ease-out` | `cubic-bezier(.2, .8, .2, 1)` (entradas) |
| `--ease-io` | `cubic-bezier(.4, 0, .2, 1)` (desplazamientos del lienzo, ida y vuelta) |

| Qué | Animación | Duración y curva | Con movimiento reducido |
|---|---|---|---|
| Vista de pieza y Aplicar | `translateX(24px)` → 0 + opacidad; el lienzo se desplaza | 220 ms salida; desplazamiento 320 ms ida y vuelta | Aparece; el lienzo salta |
| Foco de vecinos | Opacidad de aristas y etiquetas | 120 ms | Directo |
| Ajuste al soltar | Posición a la rejilla | 140 ms salida | Directo |
| Barra → panel del asistente | Escala .96 → 1 desde abajo + opacidad | 240 ms abrir · 180 ms cerrar | Aparece y desaparece |
| Grupo que se despliega | Hijos desde el centro del grupo, escala .96 → 1 + opacidad | 260 ms salida, escalonado 40 ms | En su sitio |
| Propuesta en el lienzo | Nodos: escala .96 → 1 + opacidad; aristas de conflicto: trazado (`stroke-dashoffset` sobre máscara); etiquetas de conflicto con 400 ms de retraso | 220 ms + 400 ms; etiquetas 160 ms | Todo dibujado de golpe |
| Lectura del asistente (cuando el núcleo emita pasos) | Anillo de acento: opacidad 0 → 1 → 0, una vez, escalonado 80 ms, máx. 8 nodos | 600 ms por nodo | Etiqueta fija «leído» mientras dura el paso |
| Cajón de archivos | `translateY(100%)` → 0 | 280 ms salida | Aparece |
| Hojas | Entrada: `translateY(8px)` → 0 + opacidad. Sin animación de salida: se cierran al instante | 220 ms | Directo |
| Botón al pulsar | Escala 1 → .97 (`:active`) | 120 ms salida | Sin escala |
| Capas | Fundido de las líneas del nodo y de la barra de Capas | 200 ms | Directo |
| Entrada de nodos tras adoptar o cargar | Por filas, escala .96 → 1 + opacidad, escalonado 40 ms | 220 ms | Directo |
| **Momento: el nodo confirma** | Borde de discontinuo a continuo; anillo `--ok` de opacidad 1 → 0 | 600 ms `--ease-out` | Borde continuo final, sin relevo |

Implementación: los destellos y el relevo animan un `<span class="ring">` hijo del nodo (no un
pseudoelemento). Las animaciones por JS (Web Animations API o `requestAnimationFrame`) se
registran para poder terminarlas si `prefers-reduced-motion` cambia a `reduce` durante una. Con la
preferencia, CSS fija `transition-duration: 0s` y `animation: none` en todo y elimina los
desplazamientos iniciales; el estado final siempre está completo sin script.

## Accesibilidad y rendimiento

- Objetivo WCAG 2.2 AA (no se declara certificación). Foco visible en todo: anillo de 2 px
  `--accent` con 2 px de separación (≥ 3:1 en ambos temas); nunca quitar el contorno sin
  `:focus-visible`.
- Nodos como `<button>` con tabindex itinerante; aristas `aria-hidden` con su relación en texto en
  la vista de lista (`role="tree"`) y en el Inspector. Teclas de una letra solo con el foco en el
  lienzo o la lista (2.1.4). Objetivos ≥ 24 × 24 px.
- Hojas con `<dialog>.showModal()`; paneles no modales con foco al título y devolución al cerrar.
  Anuncios corteses para propuesta, guardado, aplicado y «Probar»; `role="alert"` solo en errores.
- Excepciones de contraste registradas: E1 (aristas en reposo) y E2 (borde de nodo), justificadas
  en el shape (§12).
- Rendimiento: durante el arrastre y el desplazamiento no se re-renderiza React por evento; se
  escriben `translate` y los `d` de las aristas afectadas en `requestAnimationFrame` y se confirma
  el estado al soltar. Un solo SVG para todas las aristas. Fuentes locales. Se elimina
  `@xyflow/react`. Presupuesto orientativo: 60 nodos visibles a 60 fps en un portátil Apple
  Silicon (por medir).

## Criterios de aceptación

Los criterios medibles, con los ids de `visual-acceptance.md` y los propios de Reins
(`reins-*`), están en el shape (§12). Requisitos mínimos para dar el contrato por implementado:

1. El lienzo es la pantalla de inicio y cada vista existente es alcanzable según el mapa del
   shape (§2.1) con su comportamiento actual.
2. Ambos temas implementan todos los tokens de la tabla y pasan `contrast` con las excepciones E1
   y E2.
3. Mona Sans y Geist Mono se cargan desde archivos locales con su licencia; si fallan, la pila de
   respaldo mantiene la legibilidad.
4. `reduced-motion`, `focus`, `reins-load-budget`, `reins-one-panel` y `reins-keyboard` pasan con
   evidencia del browser-tester.
5. Ningún progreso, paso, veredicto ni conflicto se muestra sin dato real del núcleo.

## Hacer y evitar

Hacer:

- Una sola fuente por pieza: el archivo de la pieza; los campos son su cabecera.
- Contestar «¿de dónde sale?» y «¿qué capa gana?» al pedirlo (vista de pieza, Capas), no con columnas
  ni insignias en cada pieza.
- Marcar solo lo que necesita atención o es nuevo; un marcador por nodo.
- Un botón primario por región (se conserva); destructivo con color de peligro y confirmación en
  línea (se conserva).
- Estados con forma y texto; el color nunca es el único portador (se conserva).
- Monoespaciada solo para rutas, identificadores, código y diferencias (se conserva).
- Títulos de 1–4 palabras y ayudas de una frase; la explicación larga en «¿Por qué?» o en la
  documentación.
- Mantener la forma del grafo al filtrar o cambiar de ámbito: atenuar u ocultar sin recolocar.

Evitar:

- Paneles fijos a los lados, paneles de ayuda permanentes, recuentos en cabeceras que no deciden
  nada («3 subagentes · 2 MCP»).
- Asas, puertos y controles dentro de los nodos; sombras en los nodos.
- Indicadores giratorios o barras de progreso simuladas.
- Usar el acento como color de estado o los colores de estado para las capas.
- Un modal donde basta un panel o un globo (S23): las hojas son solo para la gestión.
- Formularios paralelos a un archivo.

## Decisiones aplazadas e historial mínimo

| Decisión | Estado |
|---|---|
| Tema claro (valores de este documento) | Aprobado (recomendación del shape) |
| Tema por defecto | Seguir al sistema; «Sistema · Claro · Oscuro» en Ajustes |
| «Ir a…» | `⌘P`, separado del asistente (`⌘K`) |
| Barra de título | Nativa por ahora; superpuesta aplazada |
| Posiciones del lienzo | En el núcleo, junto a cada perfil (`docs/spec/16-lienzo.md`), no en `localStorage`: sobreviven a reinstalar la aplicación |
| Pasada de `distill` por cada hoja de gestión | Biblioteca, hecha (2026-12-25); Editor y Perfiles, aplazada; no puede quitar requisitos |
| Conflictos, reglas del asistente y seguridad de propuestas | Especificados (`docs/spec/16`–`18` y `09`) e implementados en el núcleo |
| Eventos de progreso del asistente y de aplicar, deriva por pieza | Aplazados: la interfaz muestra tiempo transcurrido y resultado final, sin pasos simulados |
| Soporte en WebKitGTK (Linux) de `@starting-style`, `:has()` y gestos | Por verificar |

Historial:

- 2026-11-29 · contrato NearProd (D1–D10), aprobado.
- 2026-12-25 · Biblioteca por pestañas, respuesta al pulsar y hojas sin salida animada, aprobado por el
  usuario (`docs/design/proposals/2026-12-25-biblioteca.md`).
- 2026-12-25 · icono nuevo (`app/app-icon.svg`): rienda cosida en forma de R, bronce sobre negro, de la
  misma familia que winswitch y winpad. Aprobado por el usuario.
- 2026-12-01 · dirección «camino A · Lienzo» elegida por el usuario; contrato `lienzo-1`
  publicado por el principal con las decisiones recomendadas del shape.
