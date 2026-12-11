# Tres caminos · Especificación para maquetas del rediseño de Reins

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

- **Estado:** propuesta pendiente de elección. No es el contrato de diseño ni sustituye a
  `DESIGN.md`; ninguna decisión de aquí está aprobada.
- **Fecha:** 2026-11-30.
- **Tablero:** [`2026-11-30-explorar-rediseno-reins.html`](2026-11-30-explorar-rediseno-reins.html)
  y su resumen [`2026-11-30-explorar-rediseno-reins.md`](2026-11-30-explorar-rediseno-reins.md).
- **Para qué sirve este archivo:** que otra instancia construya una maqueta navegable de
  **un** camino sin volver a preguntar. Cada camino trae navegación, pantallas, componentes,
  estados, tokens y textos. Lo común a los tres está en la sección 1; léela primero.

## 0. Evidencia usada y límites

**Producto (solo lectura):** `README.md`, `DESIGN.md` (rechazado por el usuario),
`docs/spec/01, 02, 03, 05, 07, 09, 13, 14, 15`, `app/src/App.tsx`, `app/src/types.ts`,
`app/src/pickers.tsx`, `app/src/components.tsx`, la lista de `app/src/views/` y las capturas
de `docs/design/proposals/2026-11-revision-interfaz/capturas/` (`m5-trabajar-1440.png` y
`03b-editor-general-asistente-1440-viewport.png` revisadas).

**Referencias públicas consultadas el 2026-11-30** (sin enviar datos del usuario ni del
proyecto):

- Orca, README del repositorio `stablyai/orca`
  (<https://raw.githubusercontent.com/stablyai/orca/main/README.md>): agentes en worktrees
  paralelos, área «Needs you», «Jump Anywhere», paneles divididos con agentes, terminales y
  diferencias, cambio entre vista de chat y CLI sin perder contexto, notas sobre líneas de
  una diferencia.
- herdr, README (<https://raw.githubusercontent.com/ogulcancelik/herdr/master/README.md>) y
  la guía de Better Stack
  (<https://betterstack.com/community/guides/ai/herdr-ai-agent.md>): espacios a la
  izquierda, lista de agentes con estados `blocked`, `idle` y `working`, paneles divididos,
  pistas de atajos abajo y avisos al cambiar de estado un panel en segundo plano.
- Vercel, documentación de proyectos (<https://vercel.com/docs/projects>): el proyecto como
  unidad que agrupa despliegues, variables, ajustes y observabilidad; tablero de equipo →
  tablero de proyecto.
- Consola de AWS, sistema Cloudscape, patrón de ayuda
  (<https://cloudscape.design/patterns/general/help-system/>): enlaces «Info» junto a
  cabeceras y etiquetas que abren un panel de ayuda con contenido de la página, texto de
  restricción bajo cada campo y «Más información» para la documentación.

**Núcleo (solo lectura, para los contenidos de ejemplo de §1.2.2):** `core/src/native.rs`
(marcadores del bloque gestionado), `core/src/render.rs` (cabeceras «Gestionado por Reins»,
`developer_instructions`, `[mcp_servers.<nombre>]` con `bearer_token_env_var` y `enabled`,
`[agents] enabled`) y `core/src/resolve.rs` (`model_reasoning_effort`).

**Límites:** no se ha observado la app en Tauri ni se ha renderizado ninguna maqueta de
estos caminos; el tablero muestra muestras esquemáticas y las tipografías con su
alternativa del sistema (ninguna está instalada en el equipo). La procedencia por línea del
camino C no existe hoy en el núcleo (ver C.9). Los contenidos de archivo de §1.2.2 son
ilustrativos: la maqueta definitiva debe tomar el texto exacto de la vista previa del plan
(`Op.preview`) cuando esté disponible.

**Revisión independiente:** `2026-11-30-explorar-rediseno-reins-revision.md`. Los cambios
que provocó están anotados al final del resumen del tablero
(`2026-11-30-explorar-rediseno-reins.md`).

## 1. Común a los tres caminos

### 1.1 Lo que el usuario pidió y cómo se cubre

| Petición o queja | Cómo lo resuelve cada camino |
|---|---|
| Varias sesiones a la vez | A: rejilla de 2–4 sesiones dentro de «Sesiones». B: es la pantalla principal (paneles). C: bandeja de sesiones con su conversación al lado. |
| Interactuar con el harness nativo | Los tres conservan chat y terminal nativa sobre la misma conversación (`docs/spec/15-trabajar.md`). |
| Ver los subagentes | A: pestaña «Subagentes». B: panel de inspector siempre a mano. C: línea de tiempo de subagentes junto a la conversación. |
| «No explica, no se entiende» | Patrones de la sección 1.4, obligatorios en los tres. |
| «No muestra archivos» | Cada recurso y cada cambio muestra la ruta real y la vista previa de lo que se escribe (`Op.path` y `Op.preview` ya existen en el núcleo). |
| React Flow descartado | Ningún camino usa una librería de grafos; cada uno representa la estructura con HTML/CSS (árbol de recursos, esquema por cliente o plano por capas). |
| Moderno, tipo Vercel/AWS y Orca/herdr | A toma la consola; B, el multiplexor; C propone una tercera vía basada en archivos. |

### 1.2 Conjunto de datos de ejemplo (el mismo en las tres maquetas)

Todo lo de esta tabla es **[ejemplo]** sacado de la especificación de Reins; la maqueta lo
muestra marcado (en un pie «Datos de ejemplo» o con el sufijo `[ejemplo]` en la primera
aparición). No inventar cifras de uso, nombres de personas ni testimonios.

| Pieza | Valores de ejemplo |
|---|---|
| Política corporativa | «Política del equipo» v1.2.0 [ejemplo], fija `orchestrator.claude.model = opus` y el MCP `context7` |
| Perfil activo | «Personal» [ejemplo]; otro perfil «Revisión» [ejemplo] |
| Clientes detectados | Claude Code 2.1.332 y codex-cli 0.172.0 (versiones citadas en `docs/spec/09`) |
| Subagentes | `reviewer` (perfil), `ui-designer` (perfil), `browser-tester` (perfil) |
| MCP | `context7` (http, política), `engram` (stdio, perfil) |
| Skills | `pytest-skill` (perfil, anulada por una entrada de la política con el mismo nombre), `pdf-tools` (perfil) |
| Biblioteca | 1 skill en cuarentena: `web-scraper` [ejemplo], motivo «usa la red sin dominio permitido» |
| Variables | `CONTEXT7_API_KEY` presente, `GITHUB_TOKEN` [ejemplo] falta |
| Archivos que escribe Reins | `~/.claude/settings.json`, `~/.claude/CLAUDE.md`, `~/.claude/agents/reviewer.md`, `~/.claude.json`, `~/.codex/config.toml`, `~/.codex/AGENTS.md`, `~/.codex/agents/reviewer.toml` |
| Sesiones | «Validar login» (Claude Code, necesita respuesta, 2 subagentes), «Pasar a Vitest» (Codex, trabajando, en la terminal), «Auditar dependencias» (Claude Code, trabajando, 1 subagente), «Changelog» (Codex, se detuvo con error) — títulos [ejemplo]; carpeta `~/Projects/acme-web` [ejemplo] |
| Hooks | ninguno en el perfil de ejemplo (la pestaña Hooks muestra su estado vacío) |

#### 1.2.1 Contenido de ejemplo de Trabajar [ejemplo]

Todo este apartado es **[ejemplo]**. Duraciones y recuentos de líneas son ilustrativos y la
maqueta los marca como tales.

**«Validar login» · Claude Code · opus · Pedir permiso · `~/Projects/acme-web`**

| Orden | Elemento | Contenido |
|---|---|---|
| 1 | Mensaje del usuario | «Añade validación al formulario de acceso y que ui-designer revise los estados de error.» |
| 2 | Texto del agente | «Voy a revisar el formulario actual y después pediré a ui-designer que proponga los estados de error.» |
| 3 | Fila de herramienta | `Read src/views/Login.tsx` |
| 4 | Fila de herramienta | `Grep "validate" src/` · 6 coincidencias |
| 5 | Fila de herramienta | `Edit src/views/Login.tsx` · +18 −2 |
| 6 | Delegación | `ui-designer` · Codex · esfuerzo alto · tarea «Propón los estados de error del formulario de acceso» · estado Trabajando |
| 7 | Delegación | `browser-tester` · Claude Code · sonnet · tarea «Comprueba el formulario en 1440 y 820» · estado Terminó · resultado «3 de 3 criterios observados» |
| 8 | Petición de permiso | «Claude Code quiere ejecutar una orden» · `pnpm test -- src/views/Login.test.tsx` · «En ~/Projects/acme-web. No sale de la carpeta del proyecto.» · Permitir una vez / Permitir siempre en esta sesión / Denegar |

Archivos que tocó: `src/views/Login.tsx` (modificado), `src/views/Login.test.tsx`
(añadido), `docs/design/proposals/login-errores.md` (añadido). Cambios: diferencia de
`Login.tsx` con un bloque de validación añadido.

**«Pasar a Vitest» · Codex · solo terminal · `~/Projects/acme-web`**

```text
› Migra las pruebas de Jest a Vitest sin cambiar su comportamiento.
• Leyendo package.json y jest.config.js
• Editando vitest.config.ts
$ pnpm vitest run
  ✓ src/utils/date.test.ts
  ✓ src/views/Login.test.tsx
  … ejecutando
```

Archivos que tocó: `package.json`, `vitest.config.ts` (añadido), `jest.config.js`
(eliminado).

**«Auditar dependencias» · Claude Code · sonnet** — delegó en `reviewer` (perfil, sonnet)
con la tarea «Revisa el diff de package.json y pnpm-lock.yaml»; estado Trabajando.

**«Changelog» · Codex** — terminal cerrada; última línea visible: `codex terminó con un
error`. La maqueta no inventa el texto del error.

#### 1.2.2 Contenido de ejemplo de los archivos generados [ejemplo]

Ilustrativo y marcado **[ejemplo]**: claves y cabeceras salen del núcleo (§0), pero el
texto exacto lo dará `Op.preview`. La columna «Capa» es la que pinta el margen de C y la que
usan A y B en «Archivos generados».

**`~/.codex/config.toml`** (un cambio sin aplicar: el perfil pasó el esfuerzo de `medium`
a `high`)

| Línea | Contenido | Capa | Al aplicar |
|---|---|---|---|
| 1 | `model = "gpt-5.6"` | Perfil | sin cambios |
| 2 | `model_reasoning_effort = "high"` | Perfil | antes `"medium"` (−/+) |
| 3 | *(vacía)* | — | — |
| 4 | `[agents]` | Perfil | sin cambios |
| 5 | `enabled = true` | Perfil (delegación) | sin cambios |
| 6 | *(vacía)* | — | — |
| 7 | `[mcp_servers.context7]` | Política | sin cambios |
| 8 | `url = "https://mcp.context7.com/mcp"` | Política | sin cambios |
| 9 | `bearer_token_env_var = "CONTEXT7_API_KEY"` | Política | sin cambios |
| 10 | `enabled = true` | Reins (valor por defecto que añade Reins) | sin cambios |
| 11 | *(vacía)* | — | — |
| 12 | `[mcp_servers.engram]` | Perfil | sin cambios |
| 13 | `command = "/opt/homebrew/bin/engram"` | Perfil | sin cambios |
| 14 | `args = ["mcp", "--tools=agent"]` | Perfil | sin cambios |
| 15 | `enabled = true` | Reins | sin cambios |
| 16 | *(vacía)* | — | — |
| 17 | `[projects."/Users/[usuario]/Projects/acme-web"]` | Ajeno | — |
| 18 | `trust_level = "trusted"` | Ajeno | — |

Las instrucciones comunes no aparecen aquí porque, sin archivo base, van en el bloque de
`AGENTS.md` (abajo). Con archivo base, Codex las recibe en `developer_instructions`
(`core/src/render.rs`).

**`~/.claude/settings.json`** (deriva: alguien cambió `model` a mano)

| Línea | Contenido | Capa | Estado |
|---|---|---|---|
| 1 | `{` | — | — |
| 2 | `  "model": "opus",` | Política (gana; el perfil decía `sonnet`) | En disco: `"sonnet"` → Cambió fuera de Reins |
| 3 | `  "permissions": { "allow": ["Bash(pnpm test:*)"] }` | Ajeno | — |
| 4 | `}` | — | — |

**`~/.claude/CLAUDE.md`** (bloque gestionado; marcadores literales de `core/src/native.rs`)

| Línea | Contenido | Capa |
|---|---|---|
| 1 | `# Notas propias del usuario` [ejemplo] | Ajeno |
| 2 | *(vacía)* | — |
| 3 | `<!-- reins:begin (gestionado por Reins; no editar a mano) -->` | Reins |
| 4 | `Valida antes de declarar algo terminado.` | Política (va primero) |
| 5 | `Responde en español.` | Perfil |
| 6 | `<!-- reins:end -->` | Reins |

**`~/.codex/AGENTS.md`**: mismo bloque que `CLAUDE.md` con los mismos textos y capas.

**`~/.claude/agents/reviewer.md`** (subagente del perfil)

```markdown
---
name: reviewer
description: Revisa diffs antes de un commit. Úsalo cuando haya cambios listos.
model: sonnet
---
Revisa el diff buscando errores de lógica. No edites archivos.
```

Capa: Perfil en todas las líneas. **`~/.codex/agents/reviewer.toml`** empieza por
`# Gestionado por Reins: las ediciones manuales se detectan como deriva.` (Reins) y sigue
con `name`, `description`, `model = "gpt-5.6-luna"`, `model_reasoning_effort = "medium"` y
`developer_instructions` (Perfil); valores del ejemplo de `docs/spec/02`.

### 1.3 Vocabulario y estados (iguales en los tres)

| Concepto | Texto en la interfaz | Estado semántico | Forma además del color |
|---|---|---|---|
| Verificado por «Probar» | Verificado | success | marca de verificación o punto lleno, según el camino |
| Declarado y sin aplicar | Sin aplicar | warning | texto siempre visible |
| El cliente no lo ve | No cargado | error | texto + icono de alerta |
| Lo ve el cliente, no lo gestiona Reins | Ajeno | info | texto |
| Skill manual | Manual | neutro (muted) | texto |
| Valor personal descartado | Anulado por la política | info | texto tachado del valor personal + valor que gana |
| Editado fuera de Reins | Cambió fuera de Reins (deriva) | warning | texto + diferencia disponible |
| Sesión: necesita respuesta | Necesita tu respuesta | warning | forma propia del estado (rombo) |
| Sesión: trabajando | Trabajando | info | anillo |
| Sesión: en la terminal | En la terminal | neutro | rectángulo |
| Sesión: en espera | En espera | neutro | punto hueco |
| Sesión: error | Se detuvo con error | error | cuadrado |

Estados de archivo (los usan los tres caminos en «Archivos generados» y Cambios; C los
pone en su lista de archivos):

| Concepto | Texto | Estado semántico | Forma además del color |
|---|---|---|---|
| Coincide con lo que Reins escribiría | Al día | success | texto |
| Cambiará al aplicar (`Op.op` = create, update o remove) | Cambia al aplicar | info | texto + «+»/«−» en las líneas |
| Editado fuera de Reins (deriva) | Cambió fuera de Reins | warning | texto + diferencia disponible |
| Conflicto que bloquea la aplicación (`Op.op` = conflict) | Conflicto | error | texto + icono de alerta |

«Declarado», «instalado» y «verificado» nunca se mezclan (`AGENTS.md`, principio 5).

### 1.4 Cómo explica la interfaz lo que hace (obligatorio en los tres)

1. **Valor resuelto, nunca «hereda» a secas.** Todo valor heredado muestra el valor real y
   su origen («opus · de la política»), o «desconocido» si Reins no puede saberlo
   (contrato vigente y `pickers.tsx › Resolved`).
2. **«De dónde sale este valor».** Enlace o gesto que muestra la cadena completa en orden
   de precedencia: Política → Perfil activo → Valor nativo previo a Reins → Predeterminado
   del cliente; el paso que gana va marcado con texto («gana»). Datos: `ChainStep[]` y
   `resolveChain` (`app/src/pickers.tsx`), `Sourced.origin` (`types.ts`).
3. **Archivos visibles.** Cada recurso dice en qué archivos acaba, por cliente, con ruta
   real y vista previa (`Op.path`, `Op.preview`). Un archivo editado a mano se marca como
   deriva y se ofrece la diferencia antes de sobrescribir.
4. **Ayuda en su sitio, no en un manual.** Cada pantalla tiene una frase de qué es y para qué
   sirve, en lenguaje llano; cada campo, su texto de restricción debajo; los términos propios
   (política, perfil, subagente, MCP, skill, hook, cuarentena, deriva) tienen definición de
   una línea accesible desde donde aparecen.
   Definiciones comunes (texto literal para la maqueta; mismo texto en los tres caminos):

   | Término | Definición de una línea |
   |---|---|
   | Política | Configuración que define el equipo; siempre está activa y gana ante cualquier choque con tu perfil. |
   | Perfil | Tus preferencias con nombre; se usan donde la política no dice nada. Solo hay uno activo. |
   | Subagente | Agente especializado al que el agente principal delega una tarea, con su modelo y sus instrucciones. |
   | MCP | Servidor que da herramientas o datos externos a Claude Code o Codex; sus credenciales se guardan como nombre de variable, nunca como valor. |
   | Skill | Carpeta con instrucciones (`SKILL.md`) que el agente carga cuando la tarea lo pide. |
   | Hook | Orden que el cliente ejecuta sola ante un evento, por ejemplo antes o después de usar una herramienta. |
   | Cuarentena | Lugar donde queda una skill importada que necesita tu decisión antes de poder usarse. |
   | Deriva | Diferencia entre lo que Reins escribió y lo que hay ahora en el archivo porque alguien lo editó a mano. |

5. **Lo que pasa al pulsar.** Todo botón que escribe dice qué escribe y dónde antes de
   hacerlo («Escribirá 3 archivos en ~/.claude y ~/.codex; antes guarda un respaldo»).
6. **Límites dichos.** Donde un cliente no admite algo (Claude Code no desactiva toda la
   delegación; Codex solo tiene terminal), la interfaz lo dice junto al control, no en un
   error posterior.

### 1.5 Pantallas mínimas que debe tener cada maqueta

1. Inicio o resumen (primer uso incluido).
2. Editor de perfil con herencia explicada y archivos generados visibles con vista previa.
3. Estructura del harness sin librería de grafos.
4. Biblioteca (con cuarentena).
5. Aplicar cambios con vista previa.
6. Trabajar: varias sesiones, chat y terminal del harness, subagentes en vivo y archivos al
   lado.
7. Política corporativa (editor en el mismo esquema, con historial) — basta con el acceso y
   la cabecera; reutiliza el editor de perfil.

Variables, Adopción, Inventario y Ajustes deben tener su sitio en la navegación aunque la
maqueta no los dibuje completos.

### 1.6 Reglas visuales comunes

- Sin antetítulos (S06), sin franjas laterales de color de más de 1 px (S04), sin tarjetas
  anidadas (S13), sin cifras grandes con pie diminuto (S12), sin relleno visual sin datos
  (S24), sin `transition: all` (S19) y con rama de `prefers-reduced-motion` (S21).
- Monoespaciada solo para rutas, identificadores, TOML/JSON, terminal y diferencias (S16).
- Estados con texto y forma; el color nunca va solo.
- Foco visible con anillo de 2 px y desplazamiento de 2 px en todo lo interactivo.
- Iconos: el proyecto no tiene librería (decisión D4). La maqueta usa formas CSS y texto;
  elegir un juego de iconos queda para `shape`.
- Anchos que la maqueta debe probar: 1920, 1440, 1024 y 820 px (ventana estrecha). No hay
  versión móvil.

### 1.7 Piezas existentes que sobreviven al rediseño (comportamiento, no aspecto)

| Necesidad | Pieza actual | Ruta | Uso en el rediseño |
|---|---|---|---|
| Valor resuelto y cadena | `Resolved`, `resolveChain`, `ChainStep` | `app/src/pickers.tsx` | Base de «De dónde sale este valor» en los tres |
| Modelo y esfuerzo | `ModelPicker`, `EffortPicker` | `app/src/pickers.tsx` | Mismas opciones; nuevo aspecto |
| Origen | `OriginBadge` | `app/src/components.tsx` | Chip de origen (A, B); tinte de capa (C) |
| Diferencias | `DiffView`, `DiffLine` | `app/src/components.tsx`, `types.ts` | Aplicar cambios, asistente, deriva |
| Vista previa de archivos | `CodeView`, `Markdown`, vista `FileBrowser` | `app/src/markdown.tsx`, `app/src/views/FileBrowser.tsx` | Archivos generados y archivos de sesión |
| Terminal | `TerminalPane` (xterm 6) | `app/src/views/TerminalPane.tsx` | Terminal nativa en Trabajar |
| Sesiones | vista `Work`, `sessionEvents.ts` | `app/src/views/Work.tsx`, `app/src/sessionEvents.ts` | Chat, permisos en línea, actividad |
| Asistente | `AssistantPanel` | `app/src/views/AssistantPanel.tsx` | Panel lateral o panel de la mesa (B) |
| Pestañas, segmentos, menú | `Tabs`, `Segmented`, `Menu` | `app/src/components.tsx`, `app/src/pickers.tsx` | Mismos patrones de teclado |
| Hallazgos y progreso | `Findings`, `Busy`, `Empty`, `Alert` | `app/src/components.tsx` | Estados de carga, vacío y error |
| Plan y aplicación | `Plan`, `Op`, `ApplyReport` | `app/src/types.ts` | Aplicar cambios con vista previa |

Sale del producto: `@xyflow/react` y la vista `HarnessMap` (decisión del usuario).

---

## Camino A · Consola de recursos

**Tesis.** Reins como una consola tipo Vercel o AWS: cada pieza del harness es un recurso
con su página, su origen y sus archivos, y un panel de ayuda explica lo que se está viendo.

### A.1 Navegación global

- **Barra superior (48 px)**, de izquierda a derecha: marca «Reins»; **selector de alcance**
  con dos niveles separados por «/»: `Política del equipo [ejemplo] / Personal ▾` (el
  primero abre la política; el segundo cambia de perfil activo y avisa de que activar no
  aplica nada); a la derecha, búsqueda global (⌘K) con resultados por tipo de recurso,
  botón «Asistente», indicador de clientes (`Claude Code ✓ · Codex ✓`) y botón primario
  **«Revisar cambios (3)»** [cifra de ejemplo] que lleva a Cambios.
- **Pestañas bajo la barra (40 px):** la marca «Reins» al principio de la fila lleva al
  **Resumen** (como el logotipo de Vercel lleva al tablero del equipo); después, Harness ·
  Perfiles · Biblioteca · Sesiones · Cambios · Más ▾ (Variables, Adopción, Inventario,
  Ajustes). Pestaña activa con subrayado de 2 px en `accent` y `aria-current="page"`; en el
  Resumen, la marca lleva `aria-current="page"` y ninguna pestaña se subraya.
- **Migas en páginas de detalle:** `Harness / Subagentes / reviewer`.
- **Panel de ayuda (derecha, 320 px, plegable):** se abre con cualquier enlace «Info»
  junto a cabeceras y etiquetas; por defecto muestra la ayuda de la página. Recuerda el
  último contenido mientras no se cambie de página (patrón Cloudscape). En ventanas de
  menos de 1200 px se superpone con fondo, foco dentro y `Esc`.
- **Contenido:** centrado, ancho máximo 1280 px en tablas y 880 px en formularios.

### A.2 Pantallas

**A.2.1 Resumen.** Encabezado «Resumen» + frase «Estado de tus harnesses y lo que falta por
hacer». Tres bloques en una rejilla de dos columnas (no tarjetas iguales):
1. *Lo que requiere atención* (lista priorizada, ancho completo): «3 cambios sin aplicar»,
   «1 skill en cuarentena», «Falta la variable GITHUB_TOKEN [ejemplo]», «settings.json
   cambió fuera de Reins». Cada fila con su acción.
2. *Clientes*: tabla Claude Code / Codex con versión, carpeta, última aplicación y último
   «Probar» (fecha y resultado en texto).
3. *Harness en una línea por tipo*: «3 subagentes · 2 MCP · 2 skills · sin hooks» con
   enlace a cada pestaña (cifras del conjunto de ejemplo de §1.2).
Primer uso (sin perfiles): bloque único «Empieza por tu configuración actual» con dos
acciones: «Adoptar lo que ya tienes» (primaria) y «Crear un perfil vacío»; texto: «Reins lee
~/.claude y ~/.codex y no reescribe nada hasta que aplicas».

**A.2.2 Harness (estructura sin grafo).** «Árbol de recursos» en una tabla indentada:

| Columna | Contenido |
|---|---|
| Recurso | Árbol con sangría de 16 px por nivel: Agente principal → Subagentes → skills de cada subagente; secciones hermanas MCP, Skills, Hooks, Instrucciones |
| Origen | Chip «Política» o «Perfil»; «Anulado por la política» cuando aplica |
| Claude Code | Modelo y esfuerzo resueltos («opus · alto»), o «No se instala» |
| Codex | Igual |
| Archivos | Número de archivos y ruta del principal; al pasar el foco, lista completa |
| Estado | Resultado del último «Probar» (Verificado, No cargado, Manual, Ajeno) |

Encima: segmentado «Ambos · Claude Code · Codex», filtro por origen y botón secundario
«Probar con Claude Code ▾». Las filas se pliegan con flecha y teclado (← →). Seleccionar una
fila llena el **panel «Info»** de la derecha con ese recurso (qué es, de dónde sale con su
cadena, en qué archivos acaba y resultado de «Probar»); Intro o doble pulsación abre su
página de detalle. Es lo que enseña la muestra del tablero: lista con «Origen» y panel
«Info» del recurso seleccionado (`context7`).

**A.2.3 Detalle de recurso (p. ej. subagente `reviewer`).** Cabecera con nombre, tipo,
chip de origen y acciones (Editar, Más ▾). Pestañas internas: **General** (descripción,
instrucciones, modelo y esfuerzo por cliente con valor resuelto y «De dónde sale»),
**Archivos generados** (por cliente: ruta, operación prevista — crear, actualizar, sin
cambios — y vista previa del contenido; botón «Mostrar en Finder»), **Historial** (cambios
de política que lo afectan).

**A.2.4 Perfiles y editor de perfil.** Lista tipo tabla (nombre, descripción, piezas,
activo, última modificación) con «Activar», «Duplicar», «Exportar .reins». El editor es una
página con navegación interna a la izquierda (General, Orquestador, Delegación, Subagentes,
MCP, Skills, Hooks, Variables, Avanzado) y el formulario a la derecha; cada sección tiene
enlace «Info». **Herencia:** cada campo vacío muestra en gris el valor que se usará y su
origen («Si lo dejas vacío: opus, de la política»); si la política fija el campo, el campo
queda en solo lectura con «Lo fija la política del equipo» y el valor personal tachado.
**Archivos generados:** barra inferior fija «Este perfil escribe 7 archivos · Ver» que
despliega una bandeja con la lista de archivos y la vista previa del seleccionado, calculada
con el borrador sin guardar (marcar «borrador» en la cabecera de la vista previa).

**A.2.5 Biblioteca.** Tabla con pestañas internas «Skills (n)» y «Cuarentena (1)». Columnas:
nombre, origen (carpeta, zip, URL, GitHub), perfiles que la usan, huella abreviada, estado
del análisis. Detalle de una skill: árbol de archivos + vista previa (FileBrowser), hallazgos
por capa (estructura, reglas, revisión con agente). En cuarentena: «Aprobar», «Rechazar»,
«Pedir limpieza al agente» con diferencia propuesta.

**A.2.6 Cambios (aplicar con vista previa).** Tabla del plan agrupada por cliente: operación
(crear, actualizar, sin cambios, eliminar, conflicto), ruta, motivo. Conflictos y deriva
primero. Seleccionar una fila abre a la derecha la diferencia completa (DiffView). Pie fijo:
«Aplicar 3 cambios» (primario) con texto «Guarda un respaldo en ~/.config/reins/backups
antes de escribir» y «Revertir la última aplicación» (secundario). **Momento:** al aplicar,
cada fila avanza por «Respaldo → Escribiendo → Verificando → Hecho» con el paso real; sin
animación con movimiento reducido.

**A.2.7 Sesiones (Trabajar).** Vista de lista tipo «despliegues» de Vercel: estado,
título, cliente, carpeta, modelo, modo de permisos, actividad. Arriba: «Nueva sesión» y un
conmutador **Lista · Rejilla**. *Rejilla*: 2 o 4 sesiones a la vez en mosaico, cada una con
su cabecera (título, estado, cliente) y su conversación o terminal en vivo; las que piden
respuesta muestran la petición dentro del mosaico. *Página de sesión*: pestañas Chat ·
Terminal · Subagentes · Archivos · Cambios; el panel derecho (donde vive la ayuda) pasa a
ser el inspector «Subagentes en vivo» (árbol agente principal → subagentes con cliente,
modelo, estado y tarea) y «Archivos que tocó». Permisos en línea con «Permitir una vez»,
«Permitir siempre en esta sesión», «Denegar».

**A.2.8 Política corporativa.** Misma página que el editor de perfil, con cabecera
«Política del equipo · v1.2.0 [ejemplo]», aviso «Gana ante cualquier choque con tu perfil»
y pestaña extra «Versiones» (comparar, restaurar, exportar).

### A.3 Componentes principales

| Componente | Base existente | Nuevo o cambio |
|---|---|---|
| Barra de alcance con dos niveles | — | Nuevo (selector de política/perfil) |
| Pestañas de primer nivel | `Tabs` | Variante de navegación de página |
| Tabla de recursos y árbol indentado | — | Nuevo `ResourceTree` (tabla con `role="treegrid"`) |
| Chip de origen y de estado | `OriginBadge`, `Badge` | Estilo contorno |
| Enlace «Info» y panel de ayuda | — | Nuevo `HelpPanel` con contenido por página y por campo |
| «De dónde sale» | `Resolved` | Popover con la cadena |
| Bandeja de archivos generados | `CodeView`, `FileBrowser` | Nueva disposición fija abajo |
| Diferencia | `DiffView` | Sin cambios de comportamiento |
| Mosaico de sesiones | `Work`, `TerminalPane` | Nuevo modo rejilla |

### A.4 Estados

| Pantalla | Carga | Vacío | Error |
|---|---|---|---|
| Resumen | Filas con ancho reservado y «Detectando clientes…» | Primer uso (A.2.1) | «No se encontró Claude Code ni Codex. Instala uno de los dos o indica su carpeta en Ajustes.» |
| Harness | Árbol con filas reservadas; «Probar» muestra «Arrancando Claude Code… (hasta 4 min)» y Cancelar | «Este perfil aún no declara subagentes, MCP ni skills. Añade el primero o importa tu configuración actual.» | «Probar falló: Claude Code no respondió en 240 s. Puedes reintentar; no se ha cambiado nada.» |
| Editor | — | Sección sin elementos: «Sin subagentes. Un subagente es un agente especializado al que el principal delega tareas. Añadir subagente.» | Validación bajo el campo: «El nombre solo admite minúsculas, números y guiones (kebab-case).» |
| Biblioteca | «Analizando web-scraper: reglas automáticas…» | «La biblioteca está vacía. Importa una skill desde una carpeta, un .zip o un enlace de GitHub.» | «No se importó: el .zip supera 50 MB.» |
| Cambios | «Calculando el plan…» | «Todo está aplicado. Los archivos de Claude Code y Codex coinciden con tu perfil y la política.» | «No se aplicó: ~/.claude/settings.json cambió fuera de Reins desde la última aplicación. Revisa la diferencia antes de sobrescribirlo.» |
| Sesiones | «Abriendo la sesión…» | «No hay sesiones. Crea una para trabajar con Claude Code o Codex en una carpeta con tu perfil activo.» | «La sesión se detuvo con error. Mira el último mensaje o continúala.» |

### A.5 Tokens

**Paleta** `cool-white-slate` (catálogo, sin cambios): bg `#f7f9fa` · surface `#ecf0f2` ·
ink `#1f3038` · muted `#5d6b72` · accent `#0d7480` · accentInk `#ffffff`. Acento como texto
y como borde/foco: sí. Estados: error `#c02d2d` · éxito `#217342` · aviso `#8c5a10` · info
`#2d64b6`. Contraste medido en el tablero: texto 12,9:1, secundario 4,8:1, botón 5,5:1,
estados ≥ 5:1.

Derivados (propuestos, a validar en `shape`): divisor `#d6dee2` (decorativo, no portador de
información); borde de control = muted; fila seleccionada = surface; fondo del panel de
ayuda = `#ffffff`. El teal aparece una vez por pantalla como máximo (botón primario o
pestaña activa) además de enlaces.

**Tipografía:** Geist / Geist (neo-grotesk) y Geist Mono. Alternativa del sistema:
`"Helvetica Neue", Helvetica, Arial, system-ui…`; mono: `ui-monospace, "SF Mono", Menlo`.
Escala (densidad media): 12 (ayuda y metadatos) · 13 (tablas) · 14 (texto) · 16 (sección) ·
20 (título de página) · 24 (Resumen). Pesos 400 y 600 (500 en pestañas). Interlineado 1,45
en texto y 1,25 en títulos. Seguimiento nunca por debajo de −0,02 em.

**Espaciado** base 4: 4 · 8 · 12 · 16 · 24 · 32 · 48. Fila de tabla 36 px; control 32 px.
**Radios:** control 6 · superficie 8 · capa superpuesta 12 · chip 4. **Elevación:** solo
capas superpuestas (popover, panel de ayuda superpuesto); el resto, plano con divisores.
**Movimiento:** realimentación de 150 ms en color y opacidad; el momento de A.2.6.

### A.6 Microcopy (registro institucional-claro)

| Sitio | Texto |
|---|---|
| Frase de Harness | «Todo lo que reciben Claude Code y Codex, de dónde sale y si lo cargaron.» |
| Info de «Origen» | «Política: la define el equipo y gana siempre. Perfil: tus preferencias; se usan donde la política no dice nada.» |
| Campo vacío heredado | «Si lo dejas vacío: opus, de la política del equipo.» |
| Campo fijado | «Lo fija la política del equipo. Tu valor (sonnet) no se usa.» |
| Botón activar | «Activar perfil» · confirmación: «Activar no escribe nada. Revisa los cambios cuando quieras aplicarlos.» |
| Botón aplicar | «Aplicar 3 cambios» [cifra de ejemplo] · ayuda: «Guarda un respaldo antes de escribir.» |
| Probar | «Probar con Claude Code» · ayuda: «Arranca el cliente sin permisos de escritura y le pregunta qué tiene cargado. Tarda entre 15 s y unos minutos.» |
| Deriva | «Este archivo cambió fuera de Reins. Compara antes de sobrescribirlo.» |

### A.7 Ventana estrecha

1024 px: el panel de ayuda se superpone; la tabla de Harness oculta «Archivos». 820 px: las
pestañas pasan a «Más ▾» desde la cuarta; la rejilla de sesiones admite solo 2.

Navegación completa en esta ventana: Variables, Adopción, Inventario y Ajustes viven en
«Más ▾»; Política, en el primer nivel del selector de alcance.

### A.8 Riesgos

Puede quedar genérico (muchas consolas se parecen); Sesiones es una pestaña más y trabajar
con varias sesiones es menos directo que en B; el panel de ayuda exige escribir y mantener
contenido por pantalla y campo.

---

## Camino B · Mesa de sesiones (recomendado)

**Tesis.** Reins como un multiplexor tipo Orca o herdr: las sesiones de Claude Code y Codex
ocupan paneles en paralelo y la configuración del harness se abre como un panel más al lado
del trabajo.

### B.0 Qué conserva de la vista Trabajar actual y qué cambia

B parte de `app/src/views/Work.tsx` y de la maqueta anterior (`m5-trabajar-1440.png`), que
ya funcionan y no son lo que el usuario criticó.

| Se conserva (comportamiento) | Es nuevo en B |
|---|---|
| Estados de sesión y grupo «Necesitan tu respuesta» arriba | Mesa de 1 a 4 paneles divisibles con sesiones, terminal, archivos y configuración lado a lado |
| Chat y terminal sobre la misma conversación (`--resume`) | Conmutador Chat ↔ Terminal en la cabecera de cada panel |
| Permisos en línea con tres acciones | Franja «Harness de esta sesión» con lo que cargó cada sesión |
| Árbol de subagentes, «Archivos que tocó» y `git diff` | Configurar deja de ser otra aplicación: editor de perfil, Harness, Biblioteca y Cambios se abren como paneles |
| Notificación del sistema al pedir respuesta | Esquema por cliente en lugar del grafo; paleta de órdenes; inspector «Por qué»; paleta y tipografía nuevas |

### B.1 Navegación global

- **Riel izquierdo (240 px, plegable a 56 px con ⌘B):**
  1. Botón «Nueva sesión» (⌘N).
  2. **Sesiones** agrupadas por estado, en este orden: «Necesita tu respuesta» (siempre
     arriba, como el área «Needs you» de Orca), «Trabajando», «En espera», «Terminadas
     hoy». Cada fila: forma de estado + título + cliente y carpeta en una segunda línea +
     tiempo. Las filas se pueden arrastrar a un panel.
  3. **Harness** (separado por un divisor). Su cabecera es el resumen del harness cuando ya
     hay sesiones: «Personal · 3 subagentes · 2 MCP · 3 cambios sin aplicar» [ejemplo].
     Debajo: Perfil activo «Personal ▾», Estructura (panel Harness), Política, Biblioteca
     (con contador de cuarentena), Variables (con contador de faltantes), Cambios (n) y un
     «Más» con Adopción, Inventario y Ajustes.
     Riel plegado (56 px, sin juego de iconos por D4): cada sesión se ve como su forma de
     estado; las entradas de Harness, como su inicial en un cuadro de 28 px («P», «E»,
     «B», «V», «C», «…») con el nombre completo en la descripción emergente y en
     `aria-label`, y con su contador cuando lo hay.
  4. Pie: estado de clientes y pista de atajos («⌘K buscar · ⌘\ dividir · ⌘1–9 ir a panel»),
     como el navegador inferior de herdr.
- **Barra superior mínima (40 px):** migas del panel enfocado y, a la derecha, «Aplicar
  cambios (3)» solo si hay cambios, y «Asistente».
- **Mesa (área central):** de 1 a 4 paneles en divisiones horizontales o verticales; cada
  panel tiene cabecera de 32 px con título, conmutador **Chat ↔ Terminal** (sesiones de
  Claude Code), menú del panel (dividir, mover, cerrar) y estado.
- **Inspector derecho (320 px, plegable con ⌘I):** sigue al panel enfocado. Para una sesión:
  Subagentes en vivo · Archivos · Cambios. Para un panel de configuración: «Por qué» (cadena
  del valor seleccionado) y «Archivos generados».
- **Paleta de órdenes (⌘K):** saltar a cualquier sesión, panel o recurso; cada resultado con
  una línea que explica qué hace («Abrir el editor de perfil Personal en un panel nuevo»).

### B.2 Pantallas

**B.2.1 Inicio (mesa vacía y primer uso).** Sin sesiones, la mesa muestra un panel único
«Empezar» con dos columnas de texto: *Trabajar* («Nueva sesión: elige carpeta y cliente;
arranca con tu perfil activo») y *Tu harness* (estado en tres líneas: perfil activo, piezas
declaradas, cambios sin aplicar). Primer uso sin perfiles: lista de comprobación de tres
pasos reales — «Adoptar tu configuración actual», «Revisar lo que Reins escribiría»,
«Aplicar» — que desaparece al completarse. (El momento de B es el atajo que se revela; esta
lista no se anima.)

**Disposición inicial de la maqueta a 1440 px (con sesiones):** panel izquierdo «Validar
login» enfocado, en modo Chat; panel derecho «Pasar a Vitest», en Terminal; inspector con
los subagentes de «Validar login» (`ui-designer` trabajando, `browser-tester` terminado).
Es lo que enseña la muestra del tablero, sin el riel. El estado del harness se ve en la
cabecera del grupo Harness del riel (B.1).

**Nueva sesión** se abre como un panel de la mesa (no como diálogo, S23): ocupa el panel
enfocado o uno nuevo, con Carpeta, Cliente, Modelo y Permisos, y «Abrir sesión»; Esc lo
cierra sin crear nada.

**B.2.2 Panel de sesión (Trabajar).**
- Cabecera del panel: título, `Claude Code · opus · Pedir permiso`, carpeta en mono.
- **Franja «Harness de esta sesión»** bajo la cabecera, plegable: perfil con el que arrancó,
  modelo y modo resueltos, número de subagentes, MCP y skills; «Ver» abre el panel Harness
  filtrado a lo que esta sesión cargó. Así se ve qué configuración usa cada sesión.
- *Chat:* mensajes en Markdown, herramientas como filas compactas, cada delegación como un
  bloque con subagente, cliente, modelo, tarea y estado; peticiones de permiso en línea con
  las tres acciones; compositor con modo de permisos e imágenes.
- *Terminal:* xterm a todo el panel con la misma conversación (`--resume`); mientras está
  abierta, el chat queda en solo lectura con aviso «La terminal tiene el control».
- Codex: solo terminal; la cabecera lo dice («Codex se usa en su terminal»).
- Varias sesiones: dividir (⌘\) coloca otra sesión al lado; una sesión que pide respuesta
  en un panel no enfocado parpadea una vez su forma de estado y aparece arriba del riel; con
  la ventana en segundo plano, notificación del sistema.

**B.2.3 Inspector de sesión.** *Subagentes en vivo:* árbol agente principal → subagentes
(cliente, modelo pedido, estado con forma, tarea, tiempo); pulsar uno abre su conversación
en el inspector. *Archivos:* tocados por la sesión (M/A con texto «modificado», «añadido»)
y explorador de la carpeta; abrir un archivo lo coloca como panel de solo lectura en la
mesa. *Cambios:* `git diff` por archivo.

**B.2.4 Panel Harness (estructura sin grafo).** «Esquema por cliente»: dos columnas
alineadas por nombre, **Claude Code | Codex**, cada una un esquema indentado (Agente
principal → subagentes → sus skills; luego MCP, skills, hooks). Las filas se alinean entre
columnas: si una pieza no se instala en un cliente, su celda dice «No se instala aquí».
Cada fila: nombre, modelo/esfuerzo resueltos, forma de estado del último «Probar» y chip de
origen. Seleccionar una fila llena el inspector «Por qué». Botón «Probar con… ▾».

**B.2.5 Panel editor de perfil.** Se abre en la mesa (puede quedar al lado de una sesión).
Secciones apiladas con índice fijo a la izquierda del panel; mismos campos y reglas de
herencia que A.2.4. Lo distinto: el inspector muestra en vivo **«Archivos generados»** del
borrador (lista de archivos por cliente + vista previa del seleccionado, con las líneas que
cambian resaltadas por texto «+» y «−») y «Por qué» del campo enfocado. Al guardar, si hay
sesiones abiertas con este perfil: «2 sesiones arrancaron con la versión anterior. Se
actualizarán al reanudarlas tras aplicar.» [cifra de ejemplo].

**B.2.6 Panel Biblioteca.** Lista compacta (densidad alta) con pestañas Skills ·
Cuarentena; el detalle de la skill abre su árbol de archivos y vista previa en el inspector.

**B.2.7 Panel Cambios (aplicar).** Lista del plan por cliente con operación y ruta; la
diferencia del elemento seleccionado ocupa el resto del panel. Acción «Aplicar 3 cambios» al
pie del panel con el texto del respaldo. Tras aplicar: «Aplicado. Las sesiones abiertas
siguen con la configuración anterior hasta que las reanudes.»

**B.2.8 Política.** Panel editor con cabecera de política y pestaña «Versiones».

### B.3 Componentes principales

| Componente | Base existente | Nuevo o cambio |
|---|---|---|
| Riel de sesiones agrupado por estado | lista de sesiones de `Work` | Agrupación y arrastre a panel |
| Mesa de paneles divisibles | — | Nuevo `PaneLayout` (máx. 4, divisiones con teclado y ratón, tamaño guardado) |
| Cabecera de panel con Chat ↔ Terminal | `Work`, `TerminalPane` | Conmutador en la cabecera |
| Franja «Harness de esta sesión» | — | Nueva (datos: perfil y efectivo al arrancar) |
| Inspector contextual | Actividad y Archivos de `Work` | Contenido según el panel enfocado |
| Esquema por cliente | — | Nuevo `ClientOutline` (dos columnas alineadas) |
| Paleta de órdenes | — | Nueva `CommandPalette` |
| Permiso en línea | `Work` | Sin cambios de comportamiento |
| «Por qué» | `Resolved` | Vista de inspector |

### B.4 Estados

| Superficie | Carga | Vacío | Error |
|---|---|---|---|
| Mesa | «Abriendo Validar login…» en el panel | B.2.1 | Panel con «No se pudo abrir la carpeta ~/Projects/acme-web [ejemplo]: ya no existe. Elige otra o borra la sesión.» |
| Panel de sesión | Indicador «Trabajando · 1 min 12 s» real; nunca barra infinita sin texto | «Escribe la primera instrucción. Esta sesión usa el perfil Personal y pide permiso antes de ejecutar órdenes.» | «La terminal de «Changelog» se cerró porque codex terminó con un error. Mira las últimas líneas o reanuda la sesión.» |
| Inspector de subagentes | — | «Esta sesión aún no ha delegado en ningún subagente.» | «No se pudo leer la transcripción de Claude Code; el chat sigue funcionando.» |
| Panel Harness | «Probando con Claude Code… hasta 4 min · Cancelar» | «Tu perfil no declara piezas. Abre el editor o adopta tu configuración actual.» | «Codex no se encontró en el PATH. Indica su ruta en Ajustes.» |
| Panel Cambios | «Calculando el plan…» | «Nada que aplicar.» | Igual que A (deriva) |

### B.5 Tokens

**Paleta** `green-black-bone` (catálogo, sin cambios): bg `#161c1a` · surface `#1f2725` ·
ink `#e3e2da` · muted `#8e948d` · accent `#9fc7b8` · accentInk `#161c1a`. Acento como texto
y borde/foco: sí. Estados: error `#df7575` · éxito `#39c671` · aviso `#e69419` · info
`#6895d9`. Contraste medido en el tablero: texto 13,3:1, secundario 4,9:1, botón 9,3:1,
estados ≥ 5:1.

Derivados propuestos: divisor de paneles `#2c3532` (decorativo); panel enfocado = borde de
1 px en accent; fondo de terminal = bg (la terminal no lleva otro fondo, para que chat y
terminal sean la misma superficie); selección de fila = surface. **Tema claro obligatorio**
(los usuarios de código abierto lo pedirán y el sistema actual ya lo tiene): queda como
decisión de `shape`; no se deriva aquí para no inventar valores fuera del catálogo.

Justificación del oscuro (S25): no se elige por ser «herramienta de desarrollo», sino
porque la mesa mezcla terminal nativa con chat en paneles contiguos; un fondo claro con
terminales oscuras produce saltos de luminancia en cada división.

**Tipografía:** IBM Plex Sans / IBM Plex Sans (neo-grotesk) para toda la prosa, incluidos
los mensajes del chat; IBM Plex Mono solo para terminal, rutas, filas de herramientas,
órdenes, código y diferencias (regla 1.6). Alternativa: `"Helvetica Neue", Helvetica, Arial, system-ui…`;
mono: `ui-monospace, "SF Mono", Menlo`. Escala (densidad alta): 11 (metadatos, pistas) ·
12 (filas del riel, inspector) · 13 (chat, terminal) · 15 (cabecera de panel enfocado) ·
18 (título de panel vacío). Pesos 400 y 600. Interlineado 1,4.

**Espaciado** base 4: 2 · 4 · 8 · 12 · 16 · 24. Fila del riel 28 px; cabecera de panel 32
px; control 28 px. **Radios:** control 4 · panel 6 · capa superpuesta 8 · punto de estado
50 %. **Elevación:** ninguna en paneles; solo la paleta de órdenes y menús. **Movimiento:**
150 ms en color; el momento «Atajo que se revela» (aparece una vez junto al control tras
usarlo con el ratón y se desvanece en 2 s; con movimiento reducido, el atajo está siempre en
el menú del panel).

### B.6 Microcopy (registro directo-técnico)

| Sitio | Texto |
|---|---|
| Grupo del riel | «Necesita tu respuesta (1)» · «Trabajando (2)» · «En espera» [cifras de ejemplo] |
| Nueva sesión | Título «Nueva sesión» · campos «Carpeta», «Cliente», «Modelo» («Si no eliges: opus, de la política»), «Permisos» |
| Modos de permiso | «Solo lectura» · «Pedir permiso» · «Puede editar archivos» · «Sin restricciones» (aviso: «Ejecuta órdenes sin preguntarte.») |
| Petición de permiso | «Claude Code quiere ejecutar una orden» · «Permitir una vez» · «Permitir siempre en esta sesión» · «Denegar» |
| Terminal abierta | «La terminal tiene el control. El chat se actualiza, pero no puedes escribir aquí.» |
| Franja de harness | «Arrancó con Personal · opus · 3 subagentes · 2 MCP · Ver» |
| Por qué | «opus — gana la política del equipo. Tu perfil decía sonnet.» |
| Atajo revelado | «⌘\ divide este panel» |

### B.7 Ventana estrecha

1440 px: 2 paneles + inspector. 1024 px: el inspector se superpone; máximo 2 paneles. 820
px: un panel a la vez con pestañas de panel arriba; el riel se pliega a iconos con forma de
estado y número.

### B.8 Riesgos

Quien llega solo a configurar ve primero sesiones vacías (lo mitiga B.2.1); densidad alta y
fondo oscuro cansan a personas no técnicas; la mesa de paneles es el componente más caro de
construir y probar (teclado, tamaños, persistencia); sin worktrees (D7), dos sesiones en la
misma carpeta pueden pisarse y la interfaz debe avisarlo. Casi negro verdoso con Plex Mono
roza el cliché de recambio «oscuro con verde y monoespaciada»: se acepta porque el acento es
salvia (no ácido), la mono queda limitada a terminal y rutas y el oscuro responde a las
terminales contiguas; si al maquetar se lee como disfraz técnico, es motivo para revisarlo.

---

## Camino C · Archivos con procedencia

**Tesis.** Reins organizado por lo que realmente escribe: el navegador principal son los
archivos de Claude Code y Codex, y cada línea lleva en su margen la capa de la que sale
(política, perfil, Reins o ajeno), escrita y con un tinte de capa.

### C.1 Navegación global

- **Navegación lateral (232 px), sin numerar** (se retiró la numeración tras la revisión:
  la app abre en Archivos y no es un asistente por pasos). Orden, igual que en la muestra:
  **Archivos** (inicio; árbol `~/.claude`, `~/.claude.json`, `~/.codex`) · **Fuentes**
  (Política, Perfiles, Biblioteca, Variables, Cómo se combina) · **Sesiones**. Debajo,
  «Cambios (3)» [ejemplo] y «Más» con Adopción, Inventario y Ajustes. Archivos va primero
  porque es la tesis del camino; Fuentes es donde se edita; Sesiones, donde se usa.
- **Leyenda de capas fija** al pie de la navegación: cuatro muestras con su etiqueta —
  Política, Perfil, Reins y Ajeno (lo que no gestiona Reins) — con los tintes de C.5.
- **Barra superior (48 px):** perfil activo, búsqueda (⌘K, busca también dentro de los
  archivos) y «Revisar y aplicar».
- **Contenido:** bandeja — lista a la izquierda (360 px) y detalle a la derecha.

### C.2 Pantallas

**C.2.1 Inicio.** Pantalla «Archivos que escribe Reins» con el resumen arriba en una frase
(«Reins gestiona 7 archivos en 2 clientes; 1 cambió fuera de Reins y 2 cambiarán al
aplicar» [cifras de ejemplo]) y la bandeja de archivos. Primer uso: «Vacío que enseña» —
muestra el primer archivo que se generaría (`~/.claude/CLAUDE.md`) con su contenido anotado
y la acción «Adoptar tu configuración actual»; desaparece al aplicar por primera vez.

**C.2.2 Archivo abierto (el corazón del camino).** Cabecera: ruta en mono, cliente, «Qué es
este archivo» en una línea («Ajustes de usuario de Claude Code: modelo, hooks y permisos»),
estado (Al día, Cambia al aplicar, Cambió fuera de Reins; §1.3) y acciones (Mostrar en Finder, Ver
diferencia). Cuerpo: contenido en JetBrains Mono con un **margen de procedencia** de 88 px a
la izquierda de los números de línea: cada bloque de líneas lleva una celda tintada con el
color de su capa **y la etiqueta escrita** («Política», «Perfil», «Reins», «Ajeno»); no es
una franja de borde (S04). Contenido de ejemplo con su capa por línea: §1.2.2
(`config.toml`, `settings.json`, `CLAUDE.md`). Pasar el foco por una línea muestra su cadena en un popover:
«`model = "opus"` — Política del equipo (gana) · Perfil Personal: sonnet (anulado) · Antes de
Reins: sonnet». Las líneas que cambiarán al aplicar llevan «+»/«−» en una segunda columna.

**C.2.3 Fuentes › Perfil (editor con herencia).** Bandeja: lista de secciones (General,
Orquestador, Delegación, Subagentes, MCP, Skills, Hooks, Avanzado) y formulario. Cada
campo muestra al lado, en pequeño, **a qué archivos va**: «→ ~/.claude/settings.json ·
~/.codex/config.toml»; pulsar abre ese archivo en Archivos con las líneas del campo
resaltadas. Herencia: igual que A.2.4, con el tinte de capa en el valor heredado.

**C.2.4 Estructura sin grafo: «Plano por capas».** Pantalla en Fuentes › «Cómo se combina».
Rejilla de tres bandas horizontales apiladas: **Política**, **Perfil** y **Resultado**
(dividida en Claude Code | Codex). Cada pieza es una ficha en su banda, en la misma columna
en todas las bandas cuando se llaman igual: así `pytest-skill` aparece en Política y en
Perfil, la del Perfil tachada con «anulada», y en Resultado la que gana con los archivos
donde acaba. Sin flechas ni nodos: la alineación vertical cuenta la combinación. Las
instrucciones se ven como dos bloques que se concatenan (primero la política, marcada).

**C.2.5 Fuentes › Biblioteca.** Bandeja: skills y cuarentena a la izquierda; a la derecha,
árbol de archivos de la skill y vista previa, hallazgos por capa y decisión.

**C.2.6 Cambios (aplicar con vista previa).** Misma bandeja de archivos filtrada a los que
cambian; el detalle muestra el archivo con «+»/«−» y el margen de procedencia (se ve qué
capa provoca cada cambio). Pie fijo: «Aplicar a 3 archivos · respaldo previo». Archivos
editados a mano primero, con «Comparar las dos versiones» y la decisión explícita.

**C.2.7 Sesiones (Trabajar).** Bandeja de sesiones a la izquierda (estado con relleno,
título, cliente). Detalle en tres columnas a partir de 1440 px: **conversación** (Chat ↔
Terminal), **línea de subagentes** (línea de tiempo vertical: cada delegación con
subagente, modelo, tarea y estado; los permisos pendientes aparecen como hitos con sus
acciones) y **archivos** en dos grupos: «Configuración que cargó» (los archivos de la sección Archivos
con su versión al arrancar) y «Archivos del proyecto que tocó» (M/A y diferencia). Varias
sesiones: «Fijar» deja hasta 2 sesiones fijadas una sobre otra en la columna de
conversación.

### C.3 Componentes principales

| Componente | Base existente | Nuevo o cambio |
|---|---|---|
| Navegación en tres pasos con leyenda de capas | — | Nueva |
| Bandeja lista + detalle | `FileBrowser` | Generalizada a archivos, fuentes y sesiones |
| Visor de archivo con margen de procedencia | `CodeView` | Nuevo `ProvenanceGutter` (requiere núcleo, ver C.9) |
| Popover de cadena | `Resolved` | Contenido por línea |
| Plano por capas | — | Nuevo `LayerPlan` (CSS grid) |
| «→ a qué archivos va» en cada campo | — | Nuevo, datos de `Op.path` |
| Línea de subagentes | Actividad de `Work` | Vista de línea de tiempo |

### C.4 Estados

| Superficie | Carga | Vacío | Error |
|---|---|---|---|
| Archivos | «Leyendo ~/.claude y ~/.codex…» | «Reins aún no ha escrito nada. Activa un perfil para ver qué archivos generará.» | «No se pudo leer ~/.codex/config.toml: TOML no válido en la línea 14. Corrígelo a mano o deja que Reins lo regenere.» |
| Archivo abierto | Margen reservado con «Calculando procedencia…» | «Este archivo existe, pero Reins no escribe nada en él.» | «CLAUDE.md tiene cambios a mano y Reins no lo pisa. Compara y elige qué versión se queda.» |
| Plano por capas | — | «La política no define piezas: todo sale de tu perfil.» | — |
| Sesiones | «Abriendo la sesión…» | «No hay sesiones. Crea una desde una carpeta; verás qué configuración carga.» | «La sesión se detuvo con error. Mira el último mensaje o continúala.» |

### C.5 Tokens

**Paleta** `stone-blueprint` (catálogo, sin cambios; sustituye a `card-pastels` tras la
revisión, porque esta traía franjas que el tablero pintaba como una banda sin datos y su
fondo era casi igual al de A): bg `#dfdedb` · surface `#d3d2ce` · ink `#26251e` · muted
`#5c5a53` (oscurecido en el catálogo para llegar a 4,5:1) · accent `#2456d6` · accentInk
`#ffffff`. Acento como texto y borde/foco: sí. Estados: error `#9f2525` · éxito `#1c5f36` ·
aviso `#754b0d` · info `#265397`. El tablero mide el contraste de cada par y no marca
fallos.

La idea es una hoja de plano: papel piedra y una sola tinta azul. Ese azul queda cerca del
azul por defecto de los frameworks (S22); se mantiene solo por esa idea y, si al maquetar se
lee como un azul cualquiera, es lo primero que se cambia.

**Tintes de capa** (propuestos, derivados de la paleta; a validar en `shape`), siempre con la
etiqueta escrita y texto `ink` encima:

| Capa | Tinte | Contraste del texto | Forma además del tinte |
|---|---|---|---|
| Política | `#a7b3d0` (25 % de accent sobre surface) | 7,3:1 | etiqueta «Política» |
| Perfil | `#f0efec` (más claro que el fondo) | 13,4:1 | etiqueta «Perfil» |
| Reins | `#d3d2ce` (surface) con borde discontinuo de 1 px en muted | 10,2:1 | etiqueta «Reins» y borde discontinuo |
| Ajeno | sin tinte | muted sobre bg 5,1:1 | etiqueta «Ajeno» en muted |

Regla: los tintes de capa solo aparecen en el margen de procedencia, la leyenda y el plano
por capas; nunca en estados ni en botones. El azul: enlaces, botón primario y foco.

En la muestra del tablero, la capa se ve como etiqueta en tinta junto a cada línea y una
marca en el margen izquierdo, porque la plantilla no dibuja celdas tintadas a la izquierda;
la maqueta debe dibujar el margen de 88 px descrito en C.2.2.

**Tipografía:** Manrope / Manrope (geometric) y JetBrains Mono para el contenido de los
archivos. Alternativa: `"Avenir Next", Futura, "Century Gothic", system-ui…`; mono:
`ui-monospace, "SF Mono", Menlo`. Escala (densidad baja): 13 (metadatos) · 14 (listas) · 15
(texto) · 17 (sección) · 22 (título de pantalla) · 28 (Inicio). Código 13/20. Pesos 400 y
600.

**Espaciado** base 4: 4 · 8 · 12 · 16 · 24 · 32 · 48 · 64. Fila de lista 44 px; control 36
px. **Radios:** control 8 · superficie 12 · chip de estado 999 · celda de procedencia 4.
**Elevación:** popover de cadena y menús. **Movimiento:** 150 ms; el momento «Vacío que
enseña».

### C.6 Microcopy (registro cercano-de-oficio)

| Sitio | Texto |
|---|---|
| Archivos (frase de la sección) | «Lo que Reins escribe en Claude Code y Codex, línea a línea.» |
| Fuentes | «Lo que tú y tu equipo decidís; de aquí salen los archivos.» |
| Sesiones | «Claude Code y Codex trabajando con esos archivos.» |
| Leyenda | «Política · la define el equipo y gana» · «Perfil · tus preferencias» · «Reins · lo añade Reins para que todo funcione» · «Ajeno · no lo gestiona Reins» |
| Campo | «→ va a ~/.claude/settings.json y ~/.codex/config.toml» |
| Cadena | «model = "opus" — Política del equipo (gana) · Perfil Personal: sonnet (anulado)» |
| Aplicar | «Aplicar a 3 archivos» · «Antes guarda un respaldo que puedes restaurar.» |

### C.7 Ventana estrecha

1440 px: bandeja + detalle; en Sesiones, las tres columnas. 1024 px: Sesiones pasa a dos
columnas (conversación y pestañas Subagentes/Archivos). 820 px: la bandeja muestra lista o
detalle, con «Volver».

### C.8 Riesgos

Pone delante un concepto técnico (archivos y capas) y deja las sesiones en segundo plano,
lo contrario de lo que el usuario dice hacer cada día; los tintes de capa pueden competir
con los estados si se usan fuera del margen; el azul del acento roza S22. Con
`stone-blueprint` el fondo se separa del de A (ΔE 10 en el panel) y el contraste baja de
alto a medio.

### C.9 Hueco en el núcleo

Hoy el núcleo da el origen por **elemento** (`Sourced.origin`, anulaciones) y la vista
previa por **archivo** (`Op.preview`), pero no qué líneas del archivo generado salen de cada
elemento. El margen de procedencia por línea necesita que la traducción a formato nativo
devuelva rangos de línea por elemento. Sin eso, la maqueta puede mostrarlo, pero la
implementación tendría que limitarse a procedencia por bloque (sección TOML o archivo de
subagente).

---

## 2. Comparación y recomendación

| Dimensión | A · Consola | B · Mesa | C · Archivos |
|---|---|---|---|
| Abre con | Resumen del harness | Sesiones | Archivos que escribe Reins |
| Navegación | Superior con pestañas | Riel lateral + paneles | Lateral: Archivos, Fuentes, Sesiones |
| Estructura del harness | Árbol de recursos en tabla | Esquema por cliente en dos columnas | Plano por capas |
| Varias sesiones | Rejilla 2–4 en una pestaña | Paneles divisibles (núcleo del camino) | Hasta 2 fijadas |
| Explicación | Panel de ayuda «Info» + columna Origen | Inspector «Por qué» + franja de harness por sesión | Margen de procedencia + plano |
| Densidad | Media | Alta | Baja |
| Coste de construir | Medio | Alto (mesa de paneles) | Alto (procedencia por línea en el núcleo) |

**Recomendado: B · Mesa de sesiones.** Pone delante lo que el usuario dice hacer cada día:
varias sesiones a la vez, la terminal nativa del harness y los subagentes a la vista; la
configuración se abre como un panel más junto a la sesión, así que «de dónde sale este
valor» y los archivos generados se ven sin salir del trabajo. Conserva lo que ya funciona de
la vista Trabajar actual y rehace lo criticado, que es Configurar (B.0). Frente a A, el prudente, B
sacrifica descubribilidad para quien solo quiere configurar y obliga a cuidar el primer uso
y la densidad. C es la apuesta más atrevida y la que mejor responde a «no muestra archivos»,
pero subordina las sesiones y depende de un cambio en el núcleo. Mezcla razonable: **B con
el panel de ayuda «Info» y la columna «Origen» de A**. La recomendación no es aprobación.

## 3. Criterios para comprobar la maqueta elegida

Ids de `ui-design/references/visual-acceptance.md`, a 1920, 1440, 1024 y 820 px (sin
móvil, por ser app de escritorio; `target-size` se comprueba igualmente a 820):

- `overflow`, `collide`, `contrast`, `focus`, `reduced-motion`, `copy-tells`,
  `real-content`, `empty-visual` (ningún panel o marco vacío sin su estado vacío) y
  `target-size`.
- Propios de este rediseño (comprobables en la maqueta):
  1. Ningún valor heredado aparece sin valor resuelto y origen.
  2. Desde el editor de perfil se llega a la ruta y la vista previa de cada archivo
     generado en un paso.
  3. La estructura del harness se muestra sin librería de grafos (ninguna dependencia de
     grafos cargada en la maqueta).
  4. En Trabajar se ven al menos dos sesiones a la vez, el estado de cada una con texto y
     forma, y los subagentes en vivo de la sesión enfocada.
  5. Cada pantalla de la sección 1.5 tiene sus estados de carga, vacío y error alcanzables.
  6. Los datos de ejemplo están marcados.

## 4. Preguntas abiertas (del tablero)

- ¿Con qué pantalla debe abrirse Reins cada día: las sesiones (B) o el estado del harness
  (A y C)?
- ¿Entran ya los worktrees de git por sesión (D7)? Cambian cómo se agrupan las sesiones.
- ¿Tema claro, oscuro o ambos desde la primera versión?
