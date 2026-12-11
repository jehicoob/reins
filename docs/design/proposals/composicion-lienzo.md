# Propuesta · Composición en el lienzo (fase 6 de `docs/spec/19`)

- **Estado:** propuesta pendiente de revisión. Delta sobre el contrato aprobado `lienzo-1`
  (`DESIGN.md`, 2026-12-01). No sustituye ni copia el contrato.
- **Fecha:** 2026-12-02. Autor: `ui-designer` (operación `shape` de `ui-design`).
- **Alcance:** panel de catálogo, arrastrar y soltar piezas, conexión con tiradores, diálogo del
  asistente al conectar, selectores de corporativo y personal activos, estados del borrador.
- **Herramienta:** ninguna remota. Penpot omitido por decisión del usuario para este trabajo;
  Stitch no autorizado. Diagramas ASCII.
- **Evidencia leída:** `DESIGN.md`; `docs/spec/19-perfiles-modulares.md` (secciones «Lienzo de
  composición», «El asistente en la composición», «Exclusivo o compartido», «Traducción a los
  clientes», «Comprobaciones deterministas»); `docs/spec/16-lienzo.md`;
  `docs/design/proposals/2026-12-01-shape-lienzo.md` (§4–§7, §12); `app/src/App.tsx` (barra
  superior, `region()`, menús), `app/src/lienzo/{Canvas,graph,Inspector,Assistant,Menus,Icon}.tsx`,
  `app/src/components.tsx` (`Tabs`), `app/src/styles/lienzo.css`.
- **Límites:** análisis del código fuente, sin render observado. Las medidas de texto (pestañas)
  son estimaciones que debe confirmar el browser-tester en WKWebView. Los ejemplos de nombres
  (`ui-designer`, `stitch`, `browser-tester`, «Acme», «Orquestador Opus») salen de la spec o son
  ilustrativos; no son datos reales del usuario.

## 1. Resumen de decisiones

| # | Decisión | Estado |
|---|---|---|
| C1 | El catálogo es un **panel no modal a la izquierda** que se abre a demanda («Añadir piezas», tecla `A`, `⌘P`); el Inspector y el asistente siguen a la derecha | Propuesta |
| C2 | Con el catálogo abierto puede convivir **un** panel derecho (Inspector o asistente) si al lienzo le quedan ≥ 440 px de ancho; si no, son excluyentes. Aplicar y Archivos cierran el catálogo | **Requiere aprobación** (amplía la regla «un panel a la vez») |
| C3 | Arrastre con eventos de puntero (como el de nodos), con realce de destinos válidos y atenuación de los demás al 30 %; cada destino inválido dice por qué | Propuesta |
| C4 | Alternativa sin arrastre: en cada fila del catálogo, `Intro` abre «Añadir a…» con los destinos válidos; en el Inspector, «Conectar a…» y «Añadir una pieza» | Propuesta |
| C5 | Tiradores **solo con el catálogo abierto**, uno por nodo, **fuera** del borde y solo con puntero, foco o selección | **Requiere aprobación** (el contrato dice «Evitar asas, puertos y controles dentro de los nodos»). Alternativa B sin tiradores en §5.4 |
| C6 | Aristas de **delegación** con punta de flecha; aristas de **uso** sin punta; las del borrador, discontinuas en acento | Propuesta |
| C7 | «No se puede imponer en un cliente»: marcador nuevo con candado abierto y texto, que solo aparece en la vista del cliente afectado y en la ficha; en la vista de ese cliente la arista se dibuja como realmente queda | Propuesta |
| C8 | Conectar a un subagente o crear una delegación abre el diálogo del asistente; añadir al agente principal **no** lo abre (no hay nada que decidir), pero lo ofrece | **Requiere aprobación** (la spec dice «cada conexión abre un diálogo») |
| C9 | «Conectar sin asistente» en todos los pasos: salta el objetivo, conserva las decisiones que importan (exclusividad, Codex) y conecta de forma determinista | Propuesta |
| C10 | La propuesta del asistente en composición se **suma al borrador** («Añadir al borrador»); se guarda todo junto desde la barra superior | **Requiere aprobación** (cambia el botón de la tarjeta de propuesta en este contexto) |
| C11 | Barra superior: `Reins · [Acme v3 ▾] + [Orquestador Opus ▾]`, dos menús independientes con «Ninguno» en ambos | Propuesta |
| C12 | Borrador sin guardar en la barra derecha: «Descartar» + «Guardar n cambios» (primario); «Aplicar» se oculta hasta guardar | Propuesta |
| C13 | Las reglas de validez de los destinos (ciclos, piezas de otra capa, tipos) las da el núcleo, no la interfaz | Requisito (principio 3 de `AGENTS.md`); hueco del núcleo en §10 |

## 2. Disposición

### 2.1 1440 × 900 (ancho: catálogo + un panel derecho)

```text
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Reins  Acme v3 ▾  +  Orquestador Opus ▾      [Ambos|Claude Code|Codex]   Descartar [Guardar 3 cambios] ⋯ │  48 px
├──────────────────┬──────────────────────────────────────────────┬────────────────────────┤
│ Catálogo       × │                                              │ ui-designer          × │
│ ┌──────────────┐ │           ┌──────────────────┐               │ Subagente · Perfil     │
│ │ Buscar…      │ │           │  Instrucciones   │               │                        │
│ └──────────────┘ │           └────────┬─────────┘               │ Conexiones             │
│ Skills Subagentes│      ┌─────────────┴────────────┐            │  stitch   Solo este    │
│ MCP Hooks Instr. │      │    Agente principal      │            │  ui-design Precargada  │
│ ──────────────── │      └──┬──────────┬─────────┬──┘            │ Delega en              │
│ Personal         │         ▼          ▼         ▼               │  (ninguno)             │
│ context7         │   ┌──────────┐ ┌──────────┐ ┌──────────┐     │ Contrato               │
│ Docs actuales…   │   │ui-designer│ │browser-t.│ │ security │     │  Recibe 6 · Devuelve 3 │
│ engram   En uso  │   └────┬─────┘ └──────────┘ └──────────┘     │                        │
│ stitch           │        │                                     │ [Conectar a…]          │
│ Diseña pantal…   │   ┌────┴─────┐                               │ [Añadir una pieza]     │
│ Acme             │   │  stitch  │ Nuevo                         │                        │
│ acme-docs        │   └──────────┘                               │                        │
│ ──────────────── │                                              │                        │
│ Gestionar catálogo                                              │                        │
└──────────────────┘          [ Pide un cambio o pregunta…  ⌘K ]   └────────────────────────┘
 ↑ 12 px · 360 px · bottom 88 px                                          ↑ 400 px (existente)
```

- **Catálogo:** `top: 60px; left: 12px; width: 360px; bottom: 88px` (deja libre la franja de la
  barra del asistente: 24 + 52 + 12 px). Nivel 2 de elevación (`--surface`, borde `--line`,
  `--shadow-float`), radio 14. Igual que `.lz-side` pero en el lado izquierdo.
- **Zona libre del lienzo** (`region()`): `R.l = 12 + 360 + 24 = 396` con el catálogo abierto.
  El resto del cálculo no cambia. `ensureVisible` y `fit` ya usan `region()`.
- **Botón «Añadir piezas»:** abajo a la izquierda (`left: 16px; bottom: 24px`), simétrico a los
  controles de zoom, estilo `lz-btn solo` con icono `plus`. Se oculta con el catálogo abierto y con
  el asistente o el cajón abiertos (misma regla `away` que el zoom). Abre el catálogo y le da foco
  al campo de búsqueda.
- **Convivencia (C2):** con 1440 de ancho, catálogo + Inspector deja 620 px de lienzo y catálogo
  + asistente 448 px: conviven. Regla general en modo ancho: conviven si
  `W − 396 − ancho_derecho ≥ 440`, con `ancho_derecho` = 424 (Inspector) o 596 (asistente). Así,
  a 1280 conviven catálogo e Inspector pero no catálogo y asistente; entre 1100 y 1259 no conviven
  ninguno. Cuando no caben, abrir uno cierra el otro y deja su botón (el catálogo, «Añadir piezas»;
  el asistente, su barra).

### 2.2 960 × 700 (estrecho, < 1100 px)

```text
┌────────────────────────────────────────────────────────────────────┐
│ Reins Acme ▾ + Orquestador… ▾   [Ambos|Claude|Codex]  [Guardar 3] ⋯ │
├─────────────────────┬──────────────────────────────────────────────┤
│ Catálogo          × │          ┌──────────────────┐                │
│ ┌─────────────────┐ │          │ Agente principal │                │
│ │ Buscar…         │ │          └──┬──────┬──────┬─┘                │
│ └─────────────────┘ │       ┌─────┴┐ ┌───┴──┐ ┌─┴────┐             │
│ Skills Subag. MCP … │       │ui-de.│ │brow.│ │secur.│             │
│ ─────────────────── │       └──────┘ └─────┘ └──────┘             │
│ Personal            │ ┌──────────────────────────────────────────┐ │
│ context7            │ │ Asistente                              × │ │
│ engram       En uso │ │ ¿Qué quieres que haga ui-designer con    │ │
│ stitch              │ │ stitch?                                  │ │
│ …                   │ │ [Generar pantallas a partir de un brief] │ │
│                     │ │ Conectar sin asistente                   │ │
│ Gestionar catálogo  │ └──────────────────────────────────────────┘ │
└─────────────────────┴──────────────────────────────────────────────┘
  12 · 344 px · bottom 12          hoja inferior desde left: 368 px
```

- **Catálogo estrecho:** `top: 60px; left: 12px; width: 344px; bottom: 12px`. La barra del
  asistente ya está compacta («Asistente ⌘K», centrada) y no llega a la zona del catálogo.
- **Hojas inferiores** (Inspector, asistente; regla existente de < 1100 px): con el catálogo
  abierto empiezan a la derecha del catálogo (`left: 368px` en vez de 12 px). A 960 quedan 580 px;
  en la ventana mínima de 860 px, 480 px. Así catálogo y diálogo conviven y se puede seguir
  arrastrando mientras el asistente pregunta.
- **Zona libre:** `R.l = 368`; el borde inferior lo marca la hoja, como hoy.
- **< 960 px:** los dos selectores de perfil reducen su ancho máximo a 132 px con elipsis (§7).

### 2.3 Panel de catálogo por dentro

```text
┌ Catálogo ─────────────────────────── × ┐   título 16/600, foco al abrir va al buscador
│ [Añadiendo a ui-designer  ×]           │   ficha solo si se abrió desde una ficha (C4)
│ ┌────────────────────────────────────┐ │
│ │ Buscar en el catálogo              │ │   32 px, estilo de `.lz-cmd input`
│ └────────────────────────────────────┘ │
│ Skills  Subagentes  MCP  Hooks  Instrucciones │  pestañas, 32 px
│ ────────────────────────────────────── │
│ Personal                               │   cabecera de grupo 12 px muted
│ ┌────────────────────────────────────┐ │
│ │ context7                           │ │   fila 44 px: nombre 13/600
│ │ Documentación actual de librerías  │ │   descripción 12 muted, 1 línea con elipsis
│ ├────────────────────────────────────┤ │
│ │ engram                     En uso  │ │   «En uso»: ya está en el perfil (sigue arrastrable)
│ ├────────────────────────────────────┤ │
│ │ secret-scan   [lock] En cuarentena │ │   candado + texto; no arrastrable
│ └────────────────────────────────────┘ │
│ Acme · corporativo                     │   segundo grupo, solo con un corporativo activo
│ │ acme-docs                          │ │
│ ────────────────────────────────────── │
│ Gestionar el catálogo                  │   enlace → hoja «Biblioteca» existente
└────────────────────────────────────────┘
```

- **Pestañas por tipo:** Skills · Subagentes · MCP · Hooks · Instrucciones. Semántica de `Tabs`
  (`role="tablist"`), con aspecto de `.lz-seg` y `padding: 0 8px`. Estimación sin medir: unas
  340 px de etiquetas a 13 px; caben en el interior de 328 px (ancho) solo si la medida real es
  menor. **Respaldo** si no caben (criterio `collide`): `font-stretch: 88%` en las etiquetas (la
  técnica ya aprobada para nombres largos). Nunca desplazamiento horizontal ni recortes.
  Recuerda la última pestaña por perfil; abrir el catálogo desde una ficha («Añadir una pieza»)
  también abre en la última usada, sin heurísticas ocultas.
- **Origen:** por grupos dentro de cada pestaña, no con insignias en cada fila (DESIGN: «marcar
  solo lo que necesita atención»). Grupo «Personal» y grupo «Acme · corporativo» (nombre real del
  corporativo activo). Sin corporativo activo, solo «Personal».
- **En ámbito corporativo** (editando Acme): primero «Acme», después «Personal · se copia a Acme
  al añadirla» (spec 19: un corporativo solo usa su catálogo y Reins copia la pieza).
- **Búsqueda:** filtra la pestaña activa por nombre y descripción. Si no hay resultados en ella
  pero sí en otras: «Nada en Skills. 2 en Subagentes» con enlace que cambia de pestaña (cifra
  real). Sin resultados en ninguna: «Nada coincide con «x».» y «Gestionar el catálogo».
- **Filas:** un `<button>` por pieza (patrón de `.lz-d-list button`: nombre y línea secundaria).
  Al pulsar o con `Intro`: menú «Añadir a…» (§4.3). Arrastrar desde la fila: §4. Sin iconos por
  tipo (la pestaña ya lo dice). Estados de fila: normal · `hover` `--surface-2` · foco · «En uso»
  (texto muted a la derecha) · «En cuarentena» (candado `--muted` + texto; `aria-disabled` con el
  motivo, no se arrastra) · arrastrándose (fila al 50 %).
- **Vacío por pestaña:** «No hay MCP en tu catálogo.» + «Pedírselo al asistente» (enlace, abre el
  asistente con el borrador del mensaje) y «Gestionar el catálogo».
- **Carga y error:** la lista sale del núcleo; mientras carga, «Leyendo el catálogo» (sin
  indicador giratorio, con tiempo tras 2 s, regla del contrato); error: nota `err` con el texto
  del núcleo y «Reintentar».

## 3. Barra superior: corporativo y personal activos

```text
Reins   Acme v3 ▾   +   Orquestador Opus ▾
        └ menú A ┘       └──── menú B ───┘
```

- Dos botones `lz-btn` con `chev`, separados por un «+» en `--muted` (`aria-hidden`): dice lo que
  es la configuración efectiva («el corporativo activo más el personal activo», spec 19).
- **Nombres accesibles:** «Perfil corporativo activo: Acme, versión 3» y «Perfil personal activo:
  Orquestador Opus».
- **Ámbito que se edita** (hoy `scope`): el botón de la capa que el lienzo está editando lleva el
  relleno `--surface-2` (como el segmento pulsado del filtro) y `aria-current="true"`. Por
  defecto se edita el personal.
- **Sin corporativo activo:** el botón dice «Sin corporativo» en `--muted`. **Sin personal:**
  «Sin perfil» (texto actual).
- **Menú A (corporativo)**, con el `Menu` existente:

  ```text
  Corporativo activo                 (cabecera)
  ( ) Ninguno                solo rige tu perfil
  (•) Acme                   v3
  ( ) Acme Labs              v1
  ─────────────
  Editar Acme en el lienzo           (cambia el ámbito)
  Importar un .reins…
  Gestionar corporativos…            (hoja «Perfiles» existente)
  ```

- **Menú B (personal):**

  ```text
  Perfil personal activo
  ( ) Ninguno
  (•) Orquestador Opus
  ( ) Prueba subagente seguridad
  ─────────────
  Editar el perfil completo
  Nuevo perfil…
  Gestionar perfiles…
  ```

- **Activar** no escribe en los clientes: aviso breve «Activos: Acme + Orquestador Opus. Aún no
  se ha escrito nada en Claude Code ni en Codex.» y aparece «Aplicar n cambios» si el plan cambia.
- **Cambiar con un borrador sin guardar:** globo (`.lz-pop`) anclado al botón: «Tienes 3 cambios
  sin guardar en Orquestador Opus.» [Guardar] (primario) · [Descartar] (silencioso) · [Cancelar]
  (enlace). `Esc` = Cancelar.
- **Combinación que choca:** el análisis lo dice antes de aplicar (spec 19); la barra no añade
  nada propio, aparece en «Avisos» o en la revisión, como hoy.

## 4. Arrastrar y soltar

### 4.1 Qué se puede soltar dónde

| Pieza arrastrada | Fondo del lienzo o Agente principal | Subagente | Otros nodos |
|---|---|---|---|
| Skill | Añade a `orchestrator.skills` (para todos) | Conecta: `agents.<n>.skills` → diálogo | Inválido |
| MCP | Añade a `orchestrator.mcp` | Conecta: `agents.<n>.mcp` → diálogo | Inválido |
| Hook | Añade a `orchestrator.hooks` | Conecta: `agents.<n>.hooks` → diálogo | Inválido |
| Subagente | Añade a `[agents]` y a `orchestrator.delegates` | Delegación: `agents.<destino>.delegates` → diálogo | Inválido |
| Instrucciones | Añade al final de `orchestrator.instructions` | Inválido | Inválido |

Destinos inválidos con su motivo (texto exacto en la ficha flotante del arrastre):

| Caso | Texto |
|---|---|
| Nodo que no acepta piezas (MCP, grupo, plugin, ajeno, instrucciones) | «No se puede conectar a un MCP» (o al tipo que sea) |
| Instrucciones sobre un subagente | «Las instrucciones de un subagente se editan en su ficha» |
| Ya conectada | «Ya está conectada a ui-designer» |
| Subagente sobre sí mismo | «Un subagente no puede delegar en sí mismo» |
| Crearía un ciclo | «Crearía un ciclo: security → ui-designer → security» |
| Pieza de otra capa | «security es de Acme: se cambia editando Acme» |
| Pieza en cuarentena | No se puede empezar a arrastrar (fila deshabilitada con motivo) |

Lo que **avisa pero se permite** (la spec lo bloquea solo en un cliente): profundidad mayor de 3
en Claude Code. La ficha flotante dice «Válido · en Claude Code pasaría de 3 niveles» y el
diálogo lo repite con la opción de limitarlo a Codex.

### 4.2 Recorrido visual

```text
 fila del catálogo            lienzo
 ┌──────────────┐   arrastrar   ┌ ─ ─ ─ ─ ─ ─ ─┐   ← ficha fantasma: tamaño de nodo MCP
 │ stitch       │  ───────────▶ │    stitch     │     (168 × 52 a la escala actual), borde
 └──────────────┘               └ ─ ─ ─ ─ ─ ─ ─┘     discontinuo --accent, sin sombra
                                 Conectar a ui-designer   ← línea 12 px bajo la ficha

  destinos válidos: borde --edge-hot          destino bajo el puntero: anillo de selección
  resto de nodos y aristas: 30 %              (0 0 0 2px --bg, 0 0 0 4px --accent)
```

1. **Inicio** tras 4 px de movimiento (mismo umbral que el arrastre de nodos). Antes, un clic
   abre el menú «Añadir a…». La fila de origen baja al 50 %.
2. **Destinos:** al empezar, Reins pide al núcleo los destinos válidos de esa pieza en el
   perfil del ámbito (C13). Los válidos pasan a borde `--edge-hot`; los inválidos y sus aristas,
   al 30 % (la misma atenuación que «foco de vecinos»). El fondo es válido salvo para lo que no
   puede ir al agente principal (nada en la tabla).
3. **Encima de un destino válido:** anillo de selección en el nodo y texto bajo la ficha
   «Conectar a ui-designer» o «Delega en browser-tester». Sobre el fondo: «Añadir al agente
   principal · para todos». Encima de uno inválido: cursor `not-allowed`, sin anillo y el motivo
   de la tabla en `--muted`.
4. **Soltar en válido:** la pieza aparece en el borrador al instante (spec 19: los cambios son
   inmediatos en el borrador), con borde discontinuo `--accent` y «Nuevo»; la arista nueva
   discontinua en acento. Posición: en el fondo, donde se suelta (ajuste a 8 px, guardada en
   `canvas.json` como hoy); sobre un subagente, debajo de él (y + 96 px, sin pisar a otros; la
   disposición por filas ya deja hueco bajo los subagentes). Una skill o un hook al agente
   principal entran en su grupo, que muestra «Skills · 12 · 1 nueva».
5. **Después de soltar:** sobre un subagente (o una delegación) se abre el diálogo (§6). Al
   agente principal: aviso breve «stitch añadido para todos.» con «Deshacer» y «Pedir al
   asistente que lo integre» (C8).
6. **Soltar en inválido, fuera del lienzo o `Esc`:** cancelado. La ficha vuelve a la fila (220 ms,
   `--ease-io`); sin cambios en el borrador.
7. **Paneles abiertos:** el arrastre puede pasar por encima, pero soltar sobre un panel cancela.
   Si el destino queda bajo un panel, el lienzo no se desplaza solo durante el arrastre (evita
   saltos); el usuario puede desplazar con la rueda mientras arrastra.

**Lectores de pantalla** (región `role="status"` cortés, ya existe el patrón de anuncios):
«Arrastrando stitch. Destinos válidos: Agente principal, ui-designer, browser-tester.» · al
entrar en un destino: «Conectar a ui-designer» · al soltar: «stitch conectado a ui-designer. El
asistente pregunta el objetivo.» · al cancelar: «Cancelado».

### 4.3 Alternativa por teclado y sin arrastre

- **Desde el catálogo:** foco en una fila → `Intro` (o clic) abre `Menu`:

  ```text
  Añadir stitch a
  Agente principal          para todos
  ─────────────
  Conectar a un subagente
  ui-designer
  browser-tester
  security                  es de Acme       (deshabilitado, motivo en la pista)
  ```

  Elegir un destino hace lo mismo que soltar (incluido el diálogo). El foco vuelve a la fila al
  cerrar el menú; tras el diálogo, al nodo nuevo.
- **Desde la ficha de un subagente:** «Añadir una pieza» abre el catálogo con la ficha «Añadiendo
  a ui-designer ×»: elegir una fila conecta directamente a ese subagente. «Conectar a…» en la
  ficha de cualquier pieza conectable abre el mismo menú de destinos.
- **Teclas:** `A` (solo con el foco en el lienzo o la lista, como `C`/`L`/`O`) abre el catálogo;
  `Esc` lo cierra y devuelve el foco a quien lo abrió. En el catálogo: `Tab` buscador → pestañas
  → lista; flechas ←/→ entre pestañas (hay que añadirlas a `Tabs`, hoy no las tiene); ↑/↓ entre
  filas.
- **Vista de lista:** cada elemento del árbol tiene la misma ficha con «Conectar a…»; la lista
  enseña las relaciones nuevas en texto («Delega en browser-tester», «Solo para ui-designer»).

## 5. Conectar nodos con tiradores

### 5.1 Tipos permitidos

| Origen → destino | Significado | Escribe en la composición |
|---|---|---|
| MCP, skill o hook → subagente | El subagente la usa | `agents.<destino>.mcp/skills/hooks` |
| Subagente → subagente | El origen delega en el destino | `agents.<origen>.delegates` |
| Subagente → Agente principal | (inverso) El principal delega en él | `orchestrator.delegates` |
| Instrucciones → Agente principal | Lo lee al empezar | `orchestrator.instructions` |

Se puede tirar en cualquier sentido entre una pieza y un subagente: el significado lo da el tipo
(una pieza siempre es «usada por»). Entre dos subagentes el sentido importa: **del que delega al
que recibe**, y la ficha flotante lo dice antes de soltar («ui-designer delega en browser-tester»).

### 5.2 Opción A (recomendada): tirador contextual

```text
              ┌──────────────┐
              │   stitch     │●  ← tirador: círculo de 10 px, 8 px fuera del borde derecho,
              │ Puede usar…  │     relleno --surface, borde 1,5 px --edge-hot; zona de 24 × 24
              └──────────────┘
   arrastrar desde ● ─ ─ ─ ─ ─ ─ ─ ─ ─ ─▶ (arista provisional discontinua --edge-hot)
```

- Solo existe **con el catálogo abierto** y solo en el nodo con puntero, foco o selección. En
  reposo el lienzo sigue sin asas (se respeta `reins-load-budget`).
- Nodos con tirador: MCP, skill hija, hook hijo, subagente, instrucciones. Sin tirador: Agente
  principal (es destino), grupos plegados, plugins y piezas ajenas.
- Arrastrar desde el tirador dibuja la arista provisional y usa el mismo realce de destinos y los
  mismos textos de §4. Soltar en un válido crea la conexión y abre el diálogo (§6).
- **Clic sin arrastrar** en el tirador abre el menú «Conectar a…» (mismo que en la ficha).
- El tirador es `aria-hidden` y `tabindex=-1`: el camino de teclado es «Conectar a…» en la ficha;
  así no se añaden paradas de tabulación a cada nodo.
- Aparición con opacidad en 120 ms; con movimiento reducido, directo.

### 5.3 Aristas

| Tipo | Trazo | Fin | Etiqueta a demanda |
|---|---|---|---|
| Delegación (principal → subagente, subagente → subagente) | 1 px `--edge`, curva actual | Punta abierta de 6 px en el que recibe (`marker-end`, mismo color que el trazo, también en `--edge-hot`) | «Delega cuando…» + descripción (existente) |
| Uso (principal → pieza compartida, subagente → pieza) | 1 px `--edge` | Sin punta | «Puede usar sus herramientas» (MCP), «La tiene precargada» (skill de subagente), «Se ejecuta en sus eventos» (hook de subagente) |
| Del borrador (nueva o cambiada) | 1 px discontinuo `--accent` (`5 4`) | Según su tipo | La de su tipo |
| Conflicto | Sin cambios (discontinuo `--warn`) | — | Sin cambios |
| Provisional (arrastrando) | 1 px discontinuo `--edge-hot` | — | — |

- Pasar de la delegación sin flecha actual a flecha **cambia las aristas existentes** del
  principal a los subagentes: es intencionado para que se lea la cadena de delegación.
- Una pieza compartida que además está precargada en un subagente tiene dos aristas: principal →
  pieza y subagente → pieza.
- Las piezas exclusivas de un subagente se dibujan bajo él. Si tiene dos o más skills (o hooks)
  propios, se agrupan en «Skills · n» hijo de ese subagente, con el mismo comportamiento de grupo
  que hoy (despliegue, máximo de hijos).

### 5.4 Opción B (alternativa): sin tiradores

Si se mantiene sin cambios la regla «sin asas», la conexión entre nodos existentes se hace solo
con «Conectar a…» (ficha y clic en el nodo con el catálogo abierto abre la ficha) y arrastrando
desde el catálogo. Coste: conectar dos piezas que ya están en el lienzo pasa de un gesto a tres
(seleccionar, «Conectar a…», elegir). No se propone arrastrar un nodo encima de otro para
conectarlo: choca con mover nodos (acercar uno a otro conectaría sin querer).

### 5.5 «No se puede imponer en un cliente»

Spec 19: la exclusividad de un MCP o hook no se puede imponer en Codex, y la de una skill no se
puede imponer en Claude Code.

- **Marcador nuevo `not-enforced`:** candado abierto (icono nuevo `unlock`, 12 × 12) + texto en
  `--muted`. Prioridad 8 (la última), detrás de «En cuarentena»: es una limitación conocida y decidida, no
  algo que requiera atención. Texto por vista del filtro:
  - «Ambos»: «No exclusivo en Codex» (o «No exclusiva en Claude Code» para skills).
  - Cliente afectado: «Compartido en Codex».
  - Cliente que sí lo impone: sin marcador.
- **En la vista del cliente afectado** la arista dice la verdad: si se instala para todos, el
  nodo queda unido al Agente principal con una arista de uso discontinua `--muted` y etiqueta
  «En Codex lo reciben todos; sus instrucciones piden que solo lo use ui-designer». Si se decidió
  no instalarlo en Codex, baja al 30 % como cualquier pieza que no va a ese cliente (regla
  existente del filtro).
- **Ficha:** nota `plain` con el icono: «En Codex no se puede limitar un MCP a un subagente. Se
  instala para todos y las instrucciones de ui-designer piden usarlo solo a él.» y «Cambiar» (abre
  el paso 2 del diálogo).
- Nunca se presenta como garantizado: ni en el nodo, ni en la propuesta, ni en la lista.

## 6. Diálogo del asistente al conectar

Vive en el panel del asistente existente (`Assistant.tsx`), como una conversación guiada con pasos
deterministas al principio y la llamada al agente al final. La conexión ya está en el borrador y
dibujada mientras se responde.

### 6.1 Pasos para pieza → subagente

```text
┌ Asistente ─────────────────────────────── Claude Code ▾  × ┐
│ Conectar stitch a ui-designer · Paso 1 de 3                │  línea 12 muted, no es título
│                                                            │
│ ¿Qué quieres que haga ui-designer con stitch?              │  mensaje del asistente (13 px)
│                                                            │
│ ┊ Diseñar pantallas a partir de un brief                ┊  │  respuestas sugeridas
│ ┊ Leer diseños existentes y extraer su sistema           ┊  │  (patrón .lz-example)
│                                                            │
│ ┌──────────────────────────────────────────────────────┐   │
│ │ O escríbelo con tus palabras                    [→]  │   │  compositor existente
│ └──────────────────────────────────────────────────────┘   │
│ Conectar sin asistente                                     │  enlace (siempre visible)
└────────────────────────────────────────────────────────────┘
```

**Paso 1 · Objetivo.** Pregunta: «¿Qué quieres que haga ui-designer con stitch?». Respuestas
sugeridas: de 1 a 3, **derivadas de la descripción de la pieza** (y, en un MCP, de su
descripción declarada), sin llamar al agente para que el paso sea instantáneo. Si la pieza no
tiene descripción, no hay sugerencias: solo el campo. Las dos del ejemplo son ilustrativas.

**Paso 2 · Lo que decides tú.**

```text
│ ¿Solo para ui-designer o para todos?                       │
│ ┌──────────────────────────────┐ ┌────────────────────┐    │  patrón .lz-radios
│ │ (•) Solo ui-designer         │ │ ( ) Todos          │    │
│ └──────────────────────────────┘ └────────────────────┘    │
│ Recomendado: solo ui-designer. Usa credenciales            │  12 px; motivo con datos reales
│ (STITCH_API_KEY) y nadie más lo tiene conectado.           │
│                                                            │
│ [unlock] En Codex no se puede limitar un MCP a un         │  nota plain + icono unlock
│ subagente.                                                 │
│ ¿Qué hago allí?                                            │
│ (•) Instalarlo para todos y pedir en las instrucciones     │
│     que solo lo use ui-designer        Recomendado         │
│ ( ) No instalarlo en Codex                                 │
│                                                            │
│ Atrás                               [Preparar propuesta]   │  un primario
│ Conectar sin asistente                                     │
```

- **Recomendación exclusivo/compartido**, determinista y con su motivo escrito (nunca «la IA lo
  recomienda» sin razón). Reglas propuestas, en orden:
  1. Ya está conectada a otro subagente o al principal → «Todos» («ya la usa browser-tester»).
  2. MCP o hook con credenciales (`header_env`, `env_vars`) → «Solo <subagente>».
  3. Se soltó sobre un subagente → «Solo <subagente>» («la conectaste a un solo subagente»).
  4. Si no, «Todos».
- **Pregunta de Codex**: solo si Codex está entre los `providers` y se eligió «Solo». Para skills,
  la pregunta equivalente aparece para Claude Code: «En Claude Code una skill de un subagente
  sigue disponible para todos. ¿La instalo igualmente?» (Sí, precargada en ui-designer ·
  Recomendado / No instalarla en Claude Code). Recomendación por defecto: instalar para todos con
  instrucciones (mantiene paridad de capacidades entre clientes); el motivo se escribe.
- Si la pieza viene del catálogo personal y se edita Acme: nota «Se copiará a Acme» (spec 19).

**Paso 3 · Propuesta.** «Preparar propuesta» envía al agente el objetivo y las decisiones. Estado
de espera existente («Esperando a Claude Code · 12 s», cancelar). Llega la tarjeta de propuesta
existente con su bloque `reins-actions`: composición (conexión y modelo), instrucciones y archivo
nativo del subagente, contrato, herramientas permitidas y bloque «Delegación» del orquestador;
el núcleo enseña la diferencia y los hallazgos, incluido el aviso «Exclusividad pedida que el
cliente no puede imponer». Primario en este contexto: **«Añadir al borrador»** (C10); los nodos
pasan de «Propuesta · P1» a «Nuevo»/«Cambiado». Debajo, «Seguir añadiendo» (devuelve el foco al
catálogo) en vez de cerrar el panel.

### 6.2 Pasos para una delegación (subagente → subagente)

- Paso 1: «¿Cuándo debe ui-designer delegar en browser-tester?». Sugerencias desde la
  descripción de `browser-tester`.
- Paso 2: «¿Qué debe devolverle?». Casillas con las secciones de `returns` del contrato del
  destino (`Resultado`, `Evidencia`, `Límites`), marcadas por defecto. Si la profundidad pasa de
  3 en Claude Code: nota `warn` «En Claude Code pasaría de 3 niveles bajo la conversación
  principal; no se instalará allí.» con la opción «Solo en Codex» / «Cambiar la cadena».
- Paso 3: igual que §6.1.

### 6.3 «Conectar sin asistente»

- Visible en todos los pasos como enlace. En el paso 1 lleva al paso 2 **sin** objetivo, con el
  primario «Conectar» en lugar de «Preparar propuesta» (las decisiones de exclusividad y de
  cliente se mantienen porque cambian lo que se instala). En el paso 2, conecta con lo elegido.
- Resultado: solo cambia la composición del borrador. Reins genera de forma determinista las
  secciones «Contrato» y «Delegación» (spec 19); no se redactan instrucciones nuevas.
- Aviso breve: «stitch conectado a ui-designer. Sus instrucciones no lo mencionan todavía.» con
  «Pedir al asistente».
- **Cerrar el panel a mitad** (`Esc` o ×): la conexión queda en el borrador con la opción
  recomendada, igual que «Conectar sin asistente», y se anuncia: «Conectado con la opción
  recomendada (solo ui-designer). Puedes cambiarlo en su ficha.» con «Deshacer».
- Preferencia futura opcional (no en esta fase): «Preguntar al conectar» en «Reglas del
  asistente».

### 6.4 Sin agente o asistente desactivado

Sin Claude Code ni Codex instalado, o sin el permiso `composition`: el diálogo omite el paso 3 y
el primario del paso 2 es «Conectar»; nota existente «El asistente necesita Claude Code o Codex
instalado.» (o «El asistente no tiene permiso para cambiar la composición» con enlace a «Reglas
del asistente»).

## 7. Borrador, guardado y estados

### 7.1 Barra con borrador

```text
… ⋯ (sin cambios)
Descartar  [Guardar 3 cambios]  ⋯        (borrador sin guardar)
[Aplicar 5 cambios]  ⋯                   (guardado, sin aplicar: comportamiento actual)
```

- Con borrador, «Aplicar» se oculta: aplicar trabaja sobre lo guardado y verlo junto a un borrador
  invitaría a aplicar algo distinto de lo que se ve. Un primario por región (contrato).
- «Guardar n cambios»: el núcleo comprueba. Sin hallazgos que bloqueen y con la garantía de
  confirmación desactivada → guarda y aviso «Guardado en Orquestador Opus. Aún no se ha escrito
  nada en los clientes.» En otro caso abre el panel derecho **«Revisar el borrador»** (reutiliza
  `ApplyPanel`: filas de cambios con diferencia de `profile.toml` y hallazgos), primario «Guardar
  en el perfil». Lo que bloquea va primero y deshabilita el primario con su motivo
  (`aria-describedby`, regla existente).
- «Descartar»: globo de confirmación «¿Descartar 3 cambios del borrador?» [Descartar] (`danger`)
  · [Cancelar].
- `⌘Z` / «Deshacer» del aviso breve: deshace el último cambio del borrador (soltar, conectar,
  desconectar, reordenar).
- **< 960 px:** «Guardar 3» (el número se mantiene; nombre accesible completo).

### 7.2 Estados de nodo nuevos o ampliados

| Estado | Forma | Texto en el nodo | Color | Prioridad |
|---|---|---|---|---|
| Nuevo en el borrador | borde discontinuo `--accent` | «Nuevo» | `accent` | como «Propuesta»: borde que se suma; el texto solo si no hay otro marcador |
| Cambiado en el borrador (conexiones, modelo, orden) | borde discontinuo `--accent` | «Cambiado» | `accent` | ídem |
| Referencia rota (pieza de un corporativo inactivo) | eslabón roto (icono nuevo `unlink`) | «Necesita Acme» | `warn` | 4 (tras Conflicto; «Falta una variable» pasa a 5, y así sucesivamente) |
| No se puede imponer | candado abierto (`unlock`) | §5.5 | `muted` | 8 (la última) |
| Destino válido (arrastrando) | borde `--edge-hot` | — | — | temporal |
| Destino bajo el puntero | anillo de selección | — | — | temporal |
| Inválido (arrastrando) | 30 % | — | — | temporal |

- **Quitar o desconectar** es inmediato en el borrador (spec 19): el nodo o la arista desaparece,
  con aviso breve «stitch desconectado de ui-designer.» + «Deshacer». La lista del panel «Revisar
  el borrador» enseña lo quitado («Quita stitch de ui-designer»). Después, el asistente puede
  proponer limpiar las instrucciones que lo mencionaban (enlace en el aviso: «Limpiar
  instrucciones»).
- **Referencia rota:** el nodo se dibuja en su sitio con su marcador. Ficha: nota `warn` «security
  es de Acme, que no está activo. No se instalará hasta que actives Acme.» Primario «Activar
  Acme»; secundarios «Quitar del perfil». (Copiarla al catálogo personal no está en la spec: se
  deja como decisión abierta, §11.)
- **Ámbito corporativo:** igual que hoy, lo que no es de la política queda fantasma.
- **Perfil vacío:** el estado de centro existente añade una tercera acción, «Empezar desde el
  catálogo», que abre el catálogo y deja el «Agente principal · Sin piezas» como destino válido.

### 7.3 Ficha (Inspector) en composición

- **Agente principal:** bloques «Instrucciones» y «Delega en» como listas ordenables (`lz-list`)
  con un asa de arrastre (icono nuevo `grip`, 12 × 12, a la izquierda de cada fila, objetivo
  24 × 24) y «Quitar» por fila. Teclado: foco en la fila y `⌥` + ↑/↓ mueve (mismo modificador que
  mover nodos). Anuncio: «contrato-base, posición 1 de 3».
- **Subagente:** bloques «Conexiones» (pieza · «Solo este» o «Todos» · marcador si no se puede
  imponer · «Desconectar»), «Delega en» (ordenable), «Contrato» (resumen: «Recibe 6 campos ·
  Devuelve 3 secciones», con «Ver»). Acciones: «Añadir una pieza», «Conectar a…». El primario
  sigue la regla existente (resuelve el marcador más grave; si no, «Pedir un cambio»).
- **Pieza conectada:** «Usada por» (lista) y «Conectar a…».

## 8. Movimiento

Todo según los tokens del contrato; con `prefers-reduced-motion`, estado final directo.

| Qué | Animación | Duración y curva | Con movimiento reducido |
|---|---|---|---|
| Catálogo abre/cierra | `translateX(-24px)` → 0 + opacidad (espejo de `.lz-side`); el lienzo se desplaza | 220 ms `--ease-out`; desplazamiento 320 ms `--ease-io` | Aparece; el lienzo salta |
| Realce de destinos al empezar a arrastrar | Opacidad de nodos y aristas | 120 ms | Directo |
| Ficha fantasma | Sigue al puntero 1:1 (`translate` en `requestAnimationFrame`, sin render de React por evento) | — | Igual |
| Soltar en válido | Nodo nuevo: escala .96 → 1 + opacidad; arista: trazado con `stroke-dashoffset` | 220 ms | Dibujado de golpe |
| Cancelar | Ficha vuelve a la fila | 220 ms `--ease-io` | Desaparece |
| Tirador | Opacidad | 120 ms | Directo |
| Guardar el borrador | Borde de discontinuo a continuo; sin relevo `--ok` (el relevo se reserva para «Aplicar», el momento propio) | Instantáneo | Igual |

## 9. Mapa de componentes

Orden aplicado: reutilizar → componer → extender → crear. Rutas de `app/src`.

| Elemento | Existente y ruta | Uso / variante | Hueco | Extensión mínima |
|---|---|---|---|---|
| Selectores corporativo y personal | `Menu` (`lienzo/Menus.tsx`), `lz-btn` (`styles/lienzo.css`) | Dos menús con `heading`, `radio`, `separator`, `item` (ya admitidos) | Motivo de un elemento deshabilitado solo cabe en `hint` | Ninguna para los selectores; `aria-current` en el botón del ámbito |
| Menú «Añadir a…» / «Conectar a…» | `Menu` | `heading` + `item` con `hint`; `disabled` para inválidos | Se abre siempre hacia abajo (`top: rect.bottom + 6`): en filas bajas del catálogo se saldría | `placement` automático (arriba si no cabe), ya previsto en el shape §7.1 |
| Panel de catálogo | `.lz-panel` + patrón de `.lz-side` | Variante izquierda | No hay panel izquierdo | Crear `CatalogPanel` (clase `.lz-cat`: `left: 12px; top: 60px; width: 360px; bottom: 88px`; estrecho `width: 344px; bottom: 12px`) |
| Pestañas por tipo | `Tabs` (`components.tsx`) | `role="tablist"`/`tab` | Sin flechas ←/→ ni `aria-controls`; estilo de `app.css` | Extender `Tabs` con navegación por flechas (patrón ARIA) y variante `compact` con aspecto `.lz-seg` |
| Buscador | Estilo `.lz-cmd input` (`CommandMenu`) | 32 px de alto | — | Composición |
| Filas y cabeceras de grupo | `.lz-d-list button`, `.lz-d-list .grp` (`FilesDrawer`) | Nombre + línea secundaria | — | Crear `CatalogRow` sobre ese patrón (arrastrable, `aria-disabled` con motivo) |
| Vacío / carga / error del catálogo | `.lz-note`, `.lz-hint`, regla de tiempo transcurrido | — | — | Composición |
| Ficha fantasma de arrastre | Estilos de `.lz-node.prop` | Nodo con borde discontinuo de acento | — | Crear `DragGhost` (capa fija sobre el lienzo, `pointer-events: none`) |
| Destinos y tiradores | `Canvas.tsx` (arrastre por puntero, `dimmed`, `focusing`) | Reutiliza umbral de 4 px, `snap`, atenuación al 30 % | No hay estado de destino ni tirador | Extender `Canvas` con `dropTargets: Map<id, {valid, reason}>`, `hoverTarget`, `composing` y el tirador (§5.2) |
| Aristas de delegación/uso/borrador | `GraphEdge` (`lienzo/graph.ts`, `kind: "base" \| "child" \| "conflict"`) | — | Sin dirección ni estado de borrador | Extender `kind` con `"delegate" \| "use"` y `draft?: boolean`; un `<marker>` SVG para la punta |
| Marcadores nuevos | `MarkKind`, `MARK_PRIORITY` (`graph.ts`), `MARK_ICON` (`Icon.tsx`) | — | — | Añadir `broken-ref` (prioridad 4) y `not-enforced` (8); las demás bajan un puesto desde «Falta una variable»; estados de borrador `draft: "new" \| "changed"` en `GraphNode` |
| Iconos | `Icon.tsx` (`tri`, `rhomb`, `ring`, `lock`, `layers`, `check`, `x`, `chev`, `dots`, `gear`, `key`, `error`, `plus`, `minus`) | `plus` para «Añadir piezas» | Faltan tres glifos | Añadir `unlock`, `unlink`, `grip` (12 × 12, trazo 1,3–1,5, `currentColor`) |
| Exclusivo / compartido y opción de Codex | `.lz-radios` (`RulesSheet`) | Etiquetas con radio | — | Composición |
| Respuestas sugeridas | `.lz-example` (`Assistant.tsx`) | — | — | Composición |
| Pasos del diálogo | `Assistant` (mensajes, compositor, `lz-ask1`, tarjeta de propuesta) | Mensajes del asistente deterministas | No hay mensajes guiados con controles | Extender `Assistant` con un tipo de mensaje `connect` (pasos 1–2 locales; el 3 es el envío existente) y `AskRequest.connect` (pieza, destino, tipo) |
| Primario «Añadir al borrador» | Tarjeta de propuesta en `Assistant.tsx` | — | Hoy guarda en el perfil | Variante por contexto de composición (C10) |
| Guardar / Descartar | `lz-btn primary` y silencioso en `.lz-top-right` | — | — | Composición |
| Revisar el borrador | `ApplyPanel` (`lz-rows`, diferencias) | — | Trabaja sobre el plan de aplicar | Extender con `mode: "draft"` (filas de cambios de composición y hallazgos del núcleo) |
| Confirmaciones (cambiar perfil con borrador, descartar) | `.lz-pop` | Globo anclado | — | Composición |
| Aviso breve con «Deshacer» | `lz-toast` (`App.tsx`, `showToast(text)`) | — | Solo texto | Extender con una acción opcional (`{ text, action?: {label, run} }`), 24 × 24 mínimo, foco accesible y duración ampliada a 6 s con acción |
| Listas ordenables en la ficha | `.lz-list` (`Inspector.tsx`) | Filas con divisores | No se reordenan | Extender con asa `grip`, arrastre vertical y `⌥` + ↑/↓ |
| Vista de lista | `ListView.tsx` | Árbol accesible | Sin relaciones nuevas ni marcadores nuevos | Extender (paridad, criterio `reins-list-parity`) |

No se añade ninguna librería (arrastre propio con eventos de puntero, como el de nodos). Nota de
implementación sin verificar: Tauri 2 intercepta el arrastre de archivos de la ventana
(`dragDropEnabled`); con eventos de puntero no hay interferencia, con la API HTML5 de arrastre
habría que comprobarlo en WKWebView.

## 10. Huecos del núcleo (especificar en `docs/spec/` antes de construir)

1. **Destinos válidos** de una pieza en un perfil, con motivo por destino (ciclos, tipo, capa,
   ya conectada, profundidad por cliente). La interfaz no debe reimplementar estas reglas
   (`AGENTS.md`, principio 3). Una llamada al empezar a arrastrar.
2. **Borrador de composición:** dónde vive (memoria de la interfaz o archivo junto al perfil),
   si sobrevive a cerrar la aplicación y cómo se deshace. Propuesta de diseño: sobrevive (igual
   que las posiciones) y la interfaz avisa al volver «Tienes un borrador sin guardar».
3. **Datos de la recomendación** exclusivo/compartido: credenciales declaradas y uso por otros
   subagentes, expuestos por pieza.
4. **Lista del catálogo** por tipo y origen, con estado «en uso» y cuarentena.
5. **Permiso `composition`** del asistente visible en la interfaz.

## 11. Decisiones para el usuario

1. **Tiradores (C5):** opción A (tirador contextual fuera del nodo, solo con el catálogo abierto)
   o B (sin tiradores; «Conectar a…» y arrastre desde el catálogo). Recomendación: A. Cambia la
   regla «Evitar: asas, puertos y controles dentro de los nodos», que pasaría a «sin asas en
   reposo; un tirador fuera del nodo solo al componer».
2. **Dos paneles a la vez (C2):** catálogo + Inspector o asistente cuando caben. Recomendación: sí;
   sin ello, cada conexión cierra el catálogo y el diálogo no se ve al lado de las piezas.
3. **Diálogo al añadir al agente principal (C8):** no abrirlo (recomendado) o abrirlo siempre como
   dice la spec.
4. **Propuesta en composición (C10):** «Añadir al borrador» y guardar todo junto (recomendado) o
   guardar la propuesta directamente como hoy.
5. **Referencia rota:** ¿ofrecer «Copiar a mi catálogo» una pieza corporativa? No está en la spec.

## 12. Criterios de aceptación (para el browser-tester)

Tamaños: 1440 × 900, 1180 × 780, 960 × 700 y 860 × 560; temas claro y oscuro; WKWebView del
sistema. Se mantienen los criterios del shape §12.

| Id | Criterio | Cómo se comprueba |
|---|---|---|
| `overflow` | Sin desplazamiento horizontal con el catálogo abierto en los cuatro tamaños | `scrollWidth <= clientWidth` |
| `collide` | Catálogo, barra del asistente, zoom, Inspector y hojas inferiores no se solapan; las cinco pestañas caben sin recortes a 360 y 344 px | Cajas de elementos y captura por tamaño |
| `focus` | Foco visible y orden lógico: «Añadir piezas» → buscador → pestañas → filas → menú «Añadir a…»; `Esc` devuelve el foco a quien abrió | Recorrido con `Tab` |
| `target-size` | Tirador, asa `grip`, acción del aviso breve y «×» de la ficha «Añadiendo a» ≥ 24 × 24 | Medida |
| `contrast` | Textos de destino inválido, «Nuevo», «Necesita Acme» y «No exclusivo en Codex» ≥ 4,5:1 en ambos temas | Colores computados |
| `reduced-motion` | Con la preferencia, catálogo, soltar y cancelar muestran el estado final sin transición | Emulación + captura |
| `copy-tells` | Textos de §4–§7 sin señales de texto generado | Lectura |
| `real-content` | Respuestas sugeridas y motivos de la recomendación salen de datos reales de la pieza; sin descripción no hay sugerencias | Pieza sin descripción |
| `reins-load-budget` | Con el catálogo cerrado no hay tiradores, fichas fantasma ni realces; en reposo, ninguna asa | Captura de inicio |
| `reins-compose-panels` | A 1440 conviven catálogo + Inspector y catálogo + asistente; a 1180, abrir el asistente cierra el catálogo y deja «Añadir piezas»; Aplicar y Archivos cierran el catálogo; nunca dos paneles derechos | Abrir cada combinación |
| `reins-catalog-narrow` | A 960 y 860 el catálogo ocupa la izquierda a toda altura y la hoja inferior empieza a 368 px | Captura |
| `reins-drop-targets` | Al arrastrar un MCP, solo el principal y los subagentes propios tienen borde `--edge-hot`; el resto al 30 %; sobre un inválido se lee su motivo; soltar ahí no cambia el borrador | Interacción |
| `reins-drop-result` | Soltar una skill en un subagente crea nodo «Nuevo» bajo él y arista discontinua en acento, y abre el paso 1; soltarla en el fondo la añade al grupo sin diálogo y con «Deshacer» | Interacción |
| `reins-drop-keyboard` | Sin ratón: fila → `Intro` → destino produce el mismo resultado que soltar | Recorrido con teclado |
| `reins-connect-dialog` | Conectar un MCP con credenciales recomienda «Solo <subagente>» con su motivo, y con Codex objetivo pregunta qué hacer allí; la propuesta incluye archivo del subagente, contrato y bloque «Delegación» | Recorrido con agente real |
| `reins-connect-direct` | «Conectar sin asistente» desde el paso 1 pasa al paso 2 sin objetivo y conecta sin llamar al agente | Interacción + ausencia de proceso del agente |
| `reins-not-enforced` | MCP exclusivo: sin marcador con «Claude Code», «Compartido en Codex» con «Codex», y en la vista de Codex queda unido al principal | Capturas por filtro |
| `reins-delegation-edges` | Las aristas de delegación tienen punta en el que recibe; las de uso no | Inspección del SVG |
| `reins-draft` | Con borrador: «Descartar» + «Guardar n cambios» y sin «Aplicar»; cambiar de perfil pide guardar o descartar; guardar quita los bordes discontinuos | Recorrido |
| `reins-broken-ref` | Desactivar Acme con un personal que referencia `security` de Acme: el nodo muestra «Necesita Acme» y la ficha ofrece «Activar Acme» | Recorrido |
| `reins-active-pair` | Los dos menús tienen «Ninguno»; con corporativo «Ninguno» el botón dice «Sin corporativo»; activar no escribe en los clientes | Recorrido + archivos de los clientes sin cambios |
| `reins-list-parity` (ampliado) | La lista enseña las mismas relaciones nuevas, marcadores y estados de borrador que el lienzo | Comparar árbol y nodos |
| `reins-reorder` | Reordenar instrucciones con `⌥` + ↑/↓ en la ficha cambia el orden en el borrador y se anuncia la posición | Interacción + lector |

## 13. Desviaciones respecto al contrato `lienzo-1`

| Regla del contrato | Desviación | Motivo |
|---|---|---|
| «Como mucho un panel no modal abierto a la vez» | Catálogo + un panel derecho cuando caben (C2) | Componer exige ver piezas y diálogo a la vez |
| «Evitar: asas, puertos y controles dentro de los nodos» | Tirador fuera del nodo, solo al componer (C5, opción A) | La spec pide conectar con tiradores; se limita a cuando se compone |
| «Evitar: paneles fijos a los lados» | El catálogo es lateral pero no fijo: se abre a demanda y se cierra con `Esc` | Sin cambio de regla |
| Aristas sin dirección | Punta en las de delegación | La cadena de delegación debe leerse |
| Vocabulario de marcadores | `broken-ref` (4) y `not-enforced` (8); estados de borrador | Datos nuevos de la spec 19 |
| Barra superior: un menú de perfil | Dos menús (corporativo + personal) y controles de borrador | Spec 19 (activación independiente) |
