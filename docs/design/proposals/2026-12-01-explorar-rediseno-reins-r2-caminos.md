# Tres caminos (ronda 2) · Especificación para maquetas navegables

- **Fecha:** 2026-12-01
- **Tablero:** [`2026-12-01-explorar-rediseno-reins-r2.html`](2026-12-01-explorar-rediseno-reins-r2.html)
  · resumen en [`2026-12-01-explorar-rediseno-reins-r2.md`](2026-12-01-explorar-rediseno-reins-r2.md)
- **Estado:** propuesta pendiente de revisión independiente y de elección del usuario. No es
  un `DESIGN.md` ni autoriza implementación.

Este documento basta para construir una maqueta HTML navegable de cualquiera de los tres
caminos sin improvisar: datos de ejemplo, presupuesto de carga por pantalla, pantallas
clave, movimiento, tokens y textos. El grafo se dibuja a medida (SVG y CSS, sin librerías).

## 0. Evidencia usada y límites

| Fuente | Qué aporta |
|---|---|
| `README.md`, `docs/spec/01`, `02`, `03`, `07`, `09`, `12`, `13`, `14` | Capacidades, capas y precedencia, perfiles, biblioteca y cuarentena, asistente y sus garantías, versiones de la política, explorador, mapa y «Probar» |
| `app/src/types.ts` | Nombres reales de conceptos: `Origin` (`corporate`/`personal`), `Hook` (`event`, `matcher`, `command`), `ScanFinding`, `AgentReview`, `FileChange`, `VerifyOutcome`, `Override` |
| Ronda 2026-11-30 (`…-rediseno-reins*.md` y capturas de maquetas) | Qué se rechazó: saturación (columnas de origen, paneles de ayuda fijos, procedencia por línea, recuentos y estados por todas partes) |
| [LangSmith Studio, documentación oficial](https://docs.langchain.com/langsmith/use-studio.md) | Patrones de un grafo de agente: modo grafo frente a modo chat, nodos y claves que se pliegan, un control de «más o menos detalle», editar el estado de un nodo y bifurcar |
| [Blog de LangChain sobre Studio](https://blog.langchain.com/langgraph-studio-the-first-agent-ide), [guía de depuración](https://mintlify.com/langchain-ai/langgraph/guides/debugging) y [Analytics Vidhya](https://www.analyticsvidhya.com/blog/2025/06/langgraph-studio/) | Nodos que se resaltan mientras actúan e inspección de un nodo al pulsarlo. Son fuentes secundarias: se usan como inspiración de interacción, no como especificación |

Límites:

- Nada de esto se ha implementado ni observado en Reins. Las maquetas serán dibujos
  navegables con datos de ejemplo.
- **Huecos del núcleo** (§1.6): detectar conflictos, las reglas del asistente, el análisis de
  seguridad de una propuesta y guardar posiciones de nodos no existen hoy. Según `AGENTS.md`,
  se especifican en `docs/spec/` antes de construirse.
- No se consultó Context7 ni documentación de Tauri. Que el WebKit de Linux admita View
  Transitions no está verificado; §1.8 pide comprobar si existe y usar otra vía si no.

## 1. Común a los tres caminos

### 1.1 Lecciones de la ronda 1 convertidas en reglas

1. **Una pregunta por pantalla.** Cada pantalla de entrada se resume en una frase («¿cómo
   está montado mi harness?», «¿qué quiero cambiar?», «¿qué capa gana?»). Lo que no ayuda a
   contestarla queda a un gesto.
2. **Presupuesto de entrada:** una acción primaria, un foco visual y **como mucho siete
   grupos** de información. Cada camino lo detalla pantalla por pantalla.
3. **La procedencia es una respuesta, no una columna.** Las preguntas «¿de dónde sale?» y
   «¿qué capa gana?» se contestan al pedirlas (inspector, alternar «Capas», «¿Por qué?»).
4. **Recuentos solo cuando deciden algo.** «Aplicar 3 cambios» sí; «3 subagentes · 2 MCP»
   en cada cabecera, no.
5. **Estados por excepción.** Un nodo «al día» no lleva insignia. Solo se marca lo que
   necesita atención (conflicto, cambió fuera de Reins, no cargado) o lo que es nuevo
   (propuesta).
6. **Pocas palabras.** Títulos de 1–4 palabras, ayudas de una frase, sin párrafos fijos de
   explicación. La explicación larga vive en «¿Por qué?» o en la documentación.
7. **Sin paneles permanentes a los lados.** El inspector, el asistente y los archivos entran
   y salen. Como mucho hay **un** panel abierto a la vez, además del contenido principal.

### 1.2 Conjunto de datos de ejemplo (igual en las tres maquetas)

Todo es **[ejemplo]**. La maqueta lo dice una vez, en un pie discreto («Datos de ejemplo»),
y no repite la marca en cada línea. No inventar cifras de uso, personas ni testimonios.

**Capas**

| Capa | Contenido de ejemplo |
|---|---|
| Política corporativa | «Política del equipo» v1.2.0. Instrucciones: «Valida antes de declarar algo terminado.» y «No hagas commit sin revisión humana.». Fija `orchestrator.claude.model = "opus"`, el MCP `context7` (http, `bearer_env = "CONTEXT7_API_KEY"`) y su propia `pytest-skill`. Seguridad: nivel `standard`; no fija los dominios permitidos |
| Perfil activo | «Personal» (otro perfil: «Revisión»). Instrucciones: «Responde en español.» y «Haz commit al terminar cada tarea.». Claude Code: `sonnet` (anulado por la política). Codex: `gpt-5.6`, esfuerzo `high`. Subagentes, MCP `engram`, skills `pytest-skill` (anulada) y `pdf-tools`, hook `fmt-on-save`. Variable `GITHUB_TOKEN` declarada y ausente del entorno |
| Ajeno (no lo gestiona Reins) | Hook de `prettier` en `~/.claude/settings.json`; plugin `codex-plugin-cc` en Claude Code (solo lectura, `docs/spec/01`) |
| Clientes detectados | Claude Code 2.1.332 y codex-cli 0.172.0 (versiones citadas en `docs/spec/09`) |

**Nodos del grafo** (configuración efectiva)

| Id | Nodo | Tipo | Origen | Detalle visible en el inspector |
|---|---|---|---|---|
| n-instr | Instrucciones | `CLAUDE.md` · `AGENTS.md` | Política + Perfil | 4 líneas combinadas, primero la política |
| n-main | Agente principal | orquestador | Política (Claude) y Perfil (Codex) | Claude Code `opus` · Codex `gpt-5.6` alto |
| n-rev | reviewer | subagente | Perfil | «Revisa diffs antes de un commit. Úsalo cuando haya cambios listos.» · `sonnet` / `gpt-5.6-luna` medio |
| n-ui | ui-designer | subagente | Perfil | «Propone estados y criterios de interfaz.» |
| n-bt | browser-tester | subagente | Perfil, solo Claude Code | «Comprueba flujos en el navegador.» |
| n-c7 | context7 | MCP http | Política | `https://mcp.context7.com/mcp` · variable `CONTEXT7_API_KEY` |
| n-eng | engram | MCP stdio | Perfil | `/opt/homebrew/bin/engram mcp --tools=agent` |
| n-skills | Skills (grupo, se despliega) | grupo | mixto | `pytest-skill` (gana la política), `pdf-tools` (perfil) |
| n-hooks | Hooks (grupo, se despliega) | grupo | mixto | `fmt-on-save` (perfil) y `prettier` (ajeno) |
| n-plug | codex-plugin-cc | plugin (lectura) | Ajeno | Detectado en Claude Code; Reins no lo instala ni lo gestiona |

**Aristas** (la etiqueta solo se ve al pasar el puntero o el foco, o si la arista está en
conflicto)

| De → a | Etiqueta |
|---|---|
| n-instr → n-main | «Recibe estas instrucciones al empezar» |
| n-main → n-rev, n-ui, n-bt | «Delega cuando…» + la `description` del subagente |
| n-main → n-c7, n-eng | «Puede usar sus herramientas» |
| n-main → n-skills | «Puede cargarlas cuando encajan con su descripción» |
| n-hooks → n-main | «Se ejecutan tras Edit o Write» |
| n-plug → n-main | «Añade lo suyo; Reins no lo gestiona» |

**Escenario del asistente**

Petición del usuario: «Quiero una skill que revise la seguridad de los PR, a partir de
`github.com/[org-de-ejemplo]/agent-skills/tree/main/pr-security-check`, y que no choque con
lo que ya tengo.»

| Paso | Qué hace y qué se ve |
|---|---|
| 1 · Investiga | Lee `reviewer` (Claude Code y Codex), las skills y el plugin, los hooks de `PostToolUse` (uno propio y uno ajeno), `CLAUDE.md`/`AGENTS.md` combinados y la política v1.2.0. Importa la skill **a cuarentena** para leerla (`docs/spec/09`, «Importar y adjuntar») |
| 2 · Propone | **P1** añadir la skill `pr-security-check` al perfil. **P2** acotar la `description` de `reviewer`. **P3** dejar `fmt-on-save` solo en Codex (`providers = ["codex"]`) |
| 3 · Seguridad | Estructura correcta (`SKILL.md` con `name` y `description`). Reglas automáticas: 1 para revisar, `scripts/osv-check.sh`, línea 12: `curl -s https://api.osv.dev/v1/query` → «Usa la red con un dominio que no está en tus dominios permitidos». Sin credenciales, ofuscación, comandos destructivos ni instrucciones que manipulen al agente. Opinión del agente (Claude Code): «Consulta vulnerabilidades conocidas en OSV con los nombres y versiones del lockfile; no envía código.» Telemetría: no. Red: sí. Recomendación: revisar |
| 4 · Conflictos | **C1** `pr-security-check` y `reviewer`: las dos descripciones dicen «revisa diffs»; el agente podría cargar las dos o elegir mal. Se resuelve con P2. **C2** `fmt-on-save` (perfil) y `prettier` (ajeno), mismo evento `PostToolUse` y mismo matcher `Edit|Write`: los dos formatean el mismo archivo en Claude Code. Se resuelve con P3. Reins no toca el hook ajeno |
| 5 · Decide la persona | Seguridad: «Permitir api.osv.dev» (ajuste personal; la política no fija dominios), «Quitar el script» (pide al agente una limpieza, `docs/spec/09`) o «Dejar en cuarentena». En la maqueta se elige «Permitir api.osv.dev» |
| 6 · Revisar y aplicar | 3 cambios del perfil → 5 archivos (tabla siguiente). Guardar en el perfil → vista previa de archivos → «Aplicar con respaldo» |

Descripciones de P2:

```diff
- description: Revisa diffs antes de un commit. Úsalo cuando haya cambios listos.
+ description: Revisa diffs buscando errores de lógica antes de un commit. No cubre seguridad: para eso está pr-security-check.
```

**Archivos que cambian al aplicar**

| Archivo | Operación | Por qué |
|---|---|---|
| `~/.claude/skills/pr-security-check` | Crear (enlace a la biblioteca) | P1 |
| `~/.agents/skills/pr-security-check` | Crear (enlace a la biblioteca) | P1 |
| `~/.claude/agents/reviewer.md` | Actualizar `description` | P2 |
| `~/.codex/agents/reviewer.toml` | Actualizar `description` | P2 |
| `~/.claude/settings.json` | Actualizar: quita `fmt-on-save` de `hooks.PostToolUse` | P3 (el hook de `prettier` queda igual) |

Fragmento de `~/.claude/settings.json` después de aplicar, con el formato de hooks de Claude
Code:

```json
{
  "model": "opus",
  "hooks": {
    "PostToolUse": [
      { "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "prettier --write ." }] }
    ]
  }
}
```

Antes había un segundo elemento con `"command": "~/bin/fmt.sh"` (el de Reins).

**Conflicto de instrucciones** (para el inspector de `AGENTS.md`, fuera del escenario)

```text
<!-- reins:begin (gestionado por Reins; no editar a mano) -->
Valida antes de declarar algo terminado.        Política
No hagas commit sin revisión humana.            Política
Responde en español.                            Perfil
Haz commit al terminar cada tarea.              Perfil   ← contradice la línea 2
<!-- reins:end -->
```

Los marcadores son los literales de `core/src/native.rs` citados en la ronda 1. La capa de
cada línea solo se ve al activar «Capas» o al pasar el puntero (regla 1.1.3).

**Reglas del asistente** (contenido de la pantalla de reglas)

| Grupo | Reglas de ejemplo | ¿Editable? |
|---|---|---|
| Qué puede hacer | Leer enlaces y buscar en la web (sí) · Leer imágenes adjuntas (sí) · Importar skills de GitHub a cuarentena para analizarlas (sí) | Sí |
| Qué comprueba siempre antes de proponer | Skills y subagentes con descripciones que se solapan · Hooks propios y ajenos en el mismo evento y matcher · Instrucciones del perfil que contradicen a la política · Red, scripts y credenciales en skills nuevas · Valores que la política anula | Sí, salvo lo que fije la política (pregunta abierta) |
| Qué no hace nunca | Escribir archivos o configuración · Ver o pedir valores de secretos · Tocar hooks o archivos que no gestiona Reins | No: son garantías del núcleo (`docs/spec/09`) |
| Tus reglas | «Prefiere sonnet para subagentes de revisión.» · «Escribe las descripciones de skills en español y en una frase.» | Texto libre; viaja en cada mensaje |
| Agente | Claude Code (por defecto, el último elegido) o Codex | Sí |

### 1.3 Estados y capas (vocabulario común)

| Estado | Cuándo se ve | Forma (nunca solo color) |
|---|---|---|
| Al día | Nunca de entrada; solo en el inspector | — |
| Propuesta | Pieza o línea que el asistente propone | Borde discontinuo + texto «Propuesta» |
| Conflicto | Dos piezas que se pisan | Triángulo + «Conflicto» y la arista de conflicto con su etiqueta |
| Cambió fuera de Reins | Deriva del archivo nativo | Rombo + «Cambió fuera de Reins» |
| No cargado | «Probar» dice que el cliente no lo ve | Círculo hueco + «No cargado» |
| Ajeno | No lo gestiona Reins | Borde punteado fino + «No gestionado», sin color de estado |
| En cuarentena | Skill importada pendiente de decisión | Candado + «En cuarentena» |

Capas: **Política**, **Perfil**, **Reins** (valores que añade Reins) y **Ajeno**. Nunca usan
colores de estado. Cada camino define cómo se distinguen, siempre con su nombre escrito.

### 1.4 Grafo a medida (reglas comunes)

- SVG para aristas y elementos HTML posicionados para los nodos (texto seleccionable,
  foco nativo). Sin librerías de grafos.
- **Nodo:** nombre (14 px, peso 600) y como mucho una línea secundaria (12 px: el modelo, el
  tipo o el número de elementos de un grupo). Sin asas, sin puertos visibles y sin
  controles en el nodo.
- **Aristas:** curvas de Bézier suaves de 1 px en tono secundario. Al pasar el puntero o el
  foco sobre un nodo, se iluminan sus aristas y las demás bajan al 30 % de opacidad.
- **Grupos:** skills y hooks se pliegan en un nodo con su número («Skills · 2»). Se
  despliegan con doble clic o Intro y muestran sus elementos alrededor. A partir de 6
  elementos el despliegue es una lista dentro del nodo, no más nodos.
- **Mover:** se arrastra un nodo y las aristas le siguen. Al soltar, se ajusta a una rejilla
  de 8 px. «Ordenar» (tecla `O`) vuelve a la disposición automática por filas: instrucciones,
  agente principal, subagentes; MCP a la izquierda; skills, hooks y plugins a la derecha
  (como `docs/spec/14`). Guardar posiciones es un hueco (§1.6).
- **Lienzo:** desplazar con dos dedos o con espacio y arrastrar; zoom con pellizco o `⌘ +/−`
  (50–200 %); `⌘0` encaja todo.
- **Teclado:** `Tab` entra en el lienzo y enfoca el agente principal; las flechas recorren
  los vecinos por posición; `Intro` inspecciona; `Esc` cierra el inspector; `⌥` + flechas
  mueve el nodo enfocado 8 px.
- **Alternativa accesible:** «Ver como lista» (`L`) enseña los mismos nodos como un árbol
  navegable (`role="tree"`), con las relaciones como texto. Lector de pantalla: cada nodo
  anuncia su nombre, su tipo y sus estados excepcionales.
- **Filtro de cliente:** «Ambos · Claude Code · Codex». Lo que no se instala en el cliente
  elegido baja al 30 % y no desaparece, para que la disposición no salte.

### 1.5 Flujo del asistente (común; cada camino lo coloca distinto)

1. **Investigar:** dice qué lee mientras lo lee (progreso real, nunca un indicador
   infinito), con el tiempo transcurrido y «Cancelar» (límite de 120 s, `docs/spec/09`).
2. **Proponer:** una explicación de 1–3 frases y la lista de cambios (P1–P3), cada uno en
   una línea con su verbo.
3. **Seguridad:** un veredicto de una línea («1 cosa que revisar: usa la red») y, a demanda
   («Ver análisis»), el informe del §1.2.
4. **Conflictos:** cada conflicto en una línea con su resolución propuesta («Se resuelve con
   P2»). El detalle se abre en las dos piezas implicadas.
5. **Resultado sobre la estructura y los archivos:** las piezas propuestas aparecen en el
   grafo con el estado «Propuesta» y los conflictos como aristas etiquetadas. «Ver en
   archivos» abre la vista previa de los 5 archivos.
6. **Decidir:** «Guardar en el perfil» (no aplica nada) → vista previa → «Aplicar con
   respaldo». «Descartar» siempre visible. Lo que se envía al proveedor se dice una vez
   antes del primer uso y después queda en «¿Qué se envía?».

### 1.6 Huecos del núcleo que la maqueta da por resueltos

| Hueco | Qué haría falta | Lo usan |
|---|---|---|
| Detectar conflictos | Una función del núcleo que compare descripciones de skills y subagentes, hooks por `event` + `matcher` (propios y ajenos) e instrucciones de política frente a perfil, y devuelva conflictos con las piezas implicadas | Los tres caminos (inspector, asistente y aplicar) |
| Reglas del asistente | Guardar reglas (personales y, quizá, de la política) y añadirlas al prompt (`docs/spec/09`, paso 3) | Pantalla de reglas |
| Seguridad de una propuesta | Pasar por la validación de la biblioteca lo que la propuesta añade (hoy solo pasa al importar) | Paso 3 del asistente |
| Posiciones del grafo | Estado de interfaz por perfil, fuera de `profile.toml` | Mover nodos (pregunta abierta) |
| Comparar similitud de descripciones | Heurística o juicio del agente; el resultado se presenta como «puede solaparse», nunca como certeza | C1 |

### 1.7 Pantallas mínimas de cada maqueta

1. Inicio (con el estado normal y el vacío de primer uso).
2. Grafo de la estructura con un nodo inspeccionado.
3. Asistente investigando, proponiendo, con seguridad y conflictos, y su resultado sobre
   el grafo y los archivos.
4. Reglas del asistente.
5. Inspector o editor de una skill, un hook, el plugin y `AGENTS.md`, con su conflicto.
6. Archivos generados con vista previa.
7. Política corporativa frente al perfil.
8. Aplicar con vista previa y respaldo, con su progreso real y el error de deriva.

Cada maqueta incluye un conmutador discreto de estado (Normal · Vacío · Error) fuera del
producto, en una esquina, marcado como control de la maqueta.

### 1.8 Movimiento: reglas comunes

- Las acciones y los estados cambian **al instante**; el movimiento solo acompaña.
- Se animan solo `transform`, `opacity`, `clip-path` y `stroke-dashoffset`. Nunca
  `transition: all` (S19).
- Nada en bucle. Ningún pulso permanente para «llamar la atención».
- **`prefers-reduced-motion: reduce`:** sin desplazamientos, escalas ni trazados. Los
  cambios de vista son un corte directo (o un fundido de 1 fotograma si hace falta ocultar
  el salto), las aristas aparecen dibujadas y el estado final siempre está completo sin
  script. El JS cancela también sus animaciones si la preferencia cambia durante una.
- Transiciones entre vistas: usar `document.startViewTransition` si el WebKit de la
  plataforma lo admite (comprobar en macOS y Linux) y, si no, FLIP con la Web Animations
  API. Ninguna dependencia nueva.
- Duraciones base comunes: rápida 120 ms (respuesta al puntero), base 220 ms (paneles),
  lenta 360 ms (cambios de vista), zoom 420 ms (solo C). Curvas: salida
  `cubic-bezier(.2,.8,.2,1)`, ida y vuelta `cubic-bezier(.4,0,.2,1)`.

---

## Camino A · Lienzo (recomendado)

**Concepto:** el harness es un lienzo de nodos que mueves e inspeccionas, y el asistente flota
encima como una barra que dibuja sus propuestas sobre el mismo lienzo.

Pregunta de la pantalla de entrada: **«¿Cómo está montado mi harness?»**

### A.1 Marco de la ventana (1440 × 900)

- **Barra superior** (48 px, sin borde, fundida con el lienzo): a la izquierda «Reins» y el
  selector de perfil «Personal ▾». En el centro, el filtro «Ambos · Claude Code · Codex». A
  la derecha, el botón primario «Aplicar 3 cambios», que solo existe si hay cambios
  guardados sin aplicar (si no, no hay botón), y el menú «⋯» (Archivos, Política, Biblioteca,
  Variables, Adopción, Historial, Reglas del asistente, Ajustes).
- **Lienzo**: todo lo demás. Fondo `bg` con una rejilla de puntos al 6 % de `ink`, cada 24 px.
- **Barra del asistente** (abajo, centrada, 640 × 52 px, a 24 px del borde): «Pide un
  cambio o pregunta…» y, a la derecha, `⌘K`. Superficie `surface`, radio 14 px y sombra de
  flotación.
- **Control de zoom** (abajo a la derecha, 3 botones pequeños: −, porcentaje, +) y «Ver
  como lista».

Posiciones de los nodos (centro x, y en px, relativas a la ventana):

| Nodo | x, y | Tamaño |
|---|---|---|
| Instrucciones | 720, 150 | 200 × 52 |
| Agente principal | 720, 290 | 232 × 68 |
| reviewer · ui-designer · browser-tester | 470 / 720 / 970, 460 | 184 × 56 |
| context7 · engram | 300, 250 / 300, 340 | 168 × 52 |
| Skills · 2 · Hooks · 2 · codex-plugin-cc | 1140, 230 / 1140, 320 / 1140, 410 | 168 × 52 |

### A.2 Presupuesto de carga visual

| Pantalla | De entrada (grupos) | A demanda (gesto que lo revela) |
|---|---|---|
| Inicio = lienzo | 1 perfil · 2 filtro de cliente · 3 grafo (10 nodos) · 4 barra del asistente · 5 «Aplicar» (si hay cambios) · 6 zoom. Un solo marcador de excepción por nodo, como mucho | Capa de cada nodo (`C` o «Capas» en «⋯»), etiquetas de aristas (puntero o foco), contenido de los grupos (doble clic), modelo por cliente (inspector) |
| Inspector de nodo | Nombre, una frase de qué hace, modelo por cliente y, si existe, el conflicto en una línea. Acción primaria: «Pedir un cambio» (abre el asistente con el nodo adjunto) | «¿De dónde sale?» (despliega la cadena Política → Perfil), «Ver archivo» (cajón de archivos), «Editar» (formulario), «Probar» (verificación con el cliente) |
| Asistente trabajando | El paso actual en una línea y el lienzo con lo que lee resaltado | «Ver pasos» (lista completa), «Ver análisis» (informe de seguridad), «¿Qué se envía?» |
| Propuesta | Panel del asistente: explicación, 3 cambios, 1 línea de seguridad, 2 conflictos con su resolución, «Guardar en el perfil» (primaria) y «Descartar». En el lienzo, las piezas propuestas y las aristas de conflicto | Diferencia por cambio («Ver diferencia»), informe de seguridad, archivos afectados («Ver en archivos») |
| Archivos | Cajón inferior: pestañas por archivo y su contenido | Capa por línea («Capas»), diferencia frente al disco («Comparar») |
| Aplicar | Lista de 5 archivos con su verbo, «Aplicar con respaldo» | Diferencia de cada archivo (clic en la fila) |

### A.3 Pantallas clave

**A.3.1 Inicio.** El lienzo de A.1. El nodo `reviewer` no lleva marcador (todavía no hay
conflicto). `Skills · 2` lleva un rombo pequeño porque `pytest-skill` la anula la política. No
es un error, es información: en el inspector se lee «Gana la versión de la política». *Vacío
(primer uso):* el lienzo enseña un único nodo «Agente principal» en gris y debajo dos
acciones, «Adoptar mi configuración actual» (primaria) y «Empezar con el asistente».

**A.3.2 Grafo con inspección.** Clic en `reviewer`: el nodo se enmarca con un anillo en el
color de acento, sus aristas se iluminan y el resto baja. El inspector entra por la derecha
(400 px, sobre el lienzo, sin empujarlo; el lienzo se desplaza para que el nodo quede
visible):

```text
reviewer                                         Subagente · Perfil
Revisa diffs antes de un commit.

Claude Code   sonnet
Codex         gpt-5.6-luna · medio

[Pedir un cambio]   Editar   Ver archivo   ¿De dónde sale?
```

«¿De dónde sale?» despliega: «Claude Code: sonnet, del perfil Personal. La política no fija
este subagente.»

**A.3.3 Asistente investigando, proponiendo y analizando.** `⌘K` o clic en la barra: la
barra crece hasta un panel de 560 × 520 px anclado abajo a la derecha (el lienzo sigue
visible a la izquierda). Se escribe la petición del §1.2. Mientras investiga:

- Una línea de progreso: «Leyendo reviewer · 4 s». Debajo, «Ver pasos».
- En el lienzo, cada nodo que lee recibe un contorno de acento que aparece y se apaga una
  sola vez (no en bucle), en el orden en que lo lee.

Al terminar:

- Panel: «Propongo añadir pr-security-check y ajustar dos piezas para que no se pisen.» y
  las líneas P1–P3; «Seguridad: 1 cosa que revisar (usa la red: api.osv.dev)» con «Ver
  análisis»; «Conflictos: 2, resueltos por P2 y P3» con «Ver». Primaria: «Guardar en el
  perfil». Secundarias: «Ver en archivos» y «Descartar».
- Lienzo: el grupo Skills se despliega y aparece `pr-security-check` con borde discontinuo
  de acento y la etiqueta «Propuesta». Una arista discontinua en color de aviso une
  `pr-security-check` y `reviewer` con la etiqueta «Se solapan · P2 lo resuelve». El grupo
  Hooks se despliega: `fmt-on-save` y `prettier` (punteado, «No gestionado») unidos por
  «Mismo evento · P3 lo resuelve».
- «Ver análisis» abre en el panel el informe del §1.2 con tres bloques plegados
  (Estructura ✓, Reglas automáticas: 1 para revisar, Opinión del agente) y las tres salidas
  como botones: «Permitir api.osv.dev», «Quitar el script» y «Dejar en cuarentena».

**A.3.4 Reglas del asistente.** «⋯ › Reglas del asistente», o el engranaje del panel del
asistente. Hoja de 640 px centrada sobre el lienzo atenuado, con los cinco grupos del §1.2
como secciones de interruptores. «Qué no hace nunca» aparece con un candado y el texto
«Garantía de Reins». «Tus reglas» es un área de texto. Acción primaria: «Guardar reglas».

**A.3.5 Inspector de skill, hook, plugin y AGENTS.md.**

- *Skill `pr-security-check` (propuesta):* qué hace, «En cuarentena hasta que decidas»,
  conflicto C1 en una línea con «Ver las dos descripciones» (las enseña una sobre otra con
  la frase que se solapa subrayada) y «Ver archivos» (árbol + `SKILL.md` renderizado,
  `docs/spec/13`).
- *Hook `fmt-on-save`:* «Tras Edit o Write ejecuta ~/bin/fmt.sh · Claude Code y Codex».
  Conflicto C2 en una línea. «Ver script» abre el explorador.
- *Plugin `codex-plugin-cc`:* «Lo instalaste fuera de Reins. Reins lo ve, no lo gestiona.»
  con «Probar» y sin acciones de edición.
- *Instrucciones (`AGENTS.md`):* el bloque del §1.2 en monoespaciada. La línea 4 lleva un
  triángulo y «Contradice a la política (línea 2)». Acciones: «Quitar del perfil»
  (primaria), «Pedir al asistente que la reescriba» y «Mantener».

**A.3.6 Archivos generados.** «Ver archivo» o «⋯ › Archivos»: un cajón sube desde abajo hasta
el 55 % de la altura; el lienzo queda visible arriba con el nodo de origen resaltado. A la
izquierda del cajón, la lista de archivos (solo nombres; la ruta completa en el título del
archivo abierto). A la derecha, el contenido con números de línea. Con una propuesta
pendiente, las líneas que cambian se ven como diferencia. «Capas» pinta un margen de 4 px
por línea y escribe la capa al pasar el puntero.

**A.3.7 Política frente a perfil.** Selector de perfil › «Política del equipo» o `C`
(«Capas»): el lienzo no cambia de forma, solo de lectura. Cada nodo lleva su capa escrita
debajo del nombre (Política, Perfil, Ajeno) y el relleno se separa por luminosidad:
`surface` para el perfil, `surface` + 4 % de `ink` para la política y transparente con borde
punteado para lo ajeno. El agente principal se divide en dos mitades (Claude Code: Política
`opus`, que anula `sonnet` del perfil, tachado; Codex: Perfil). Arriba aparece una sola
frase: «La política gana en 2 valores.», con «Ver cuáles». Editar la política abre el mismo
lienzo con la política sola y su versión (v1.2.0) junto al nombre; el historial está en
«⋯ › Historial».

**A.3.8 Aplicar.** «Aplicar 3 cambios»: el panel derecho (400 px) lista los 5 archivos del
§1.2 con su verbo («Crear», «Actualizar»). Clic en una fila → su diferencia. Pie: «Se guarda
un respaldo antes de escribir. Puedes revertirlo en Historial.» Primaria: «Aplicar con
respaldo». Durante la aplicación, cada fila muestra su paso real (Respaldo → Escritura →
Verificación). Al terminar, los nodos afectados confirman (momento A.4). *Error (deriva):*
«No se aplicó: ~/.claude/settings.json cambió fuera de Reins. Compara antes de
sobrescribirlo.», con «Comparar» (primaria) y «Sobrescribir de todos modos».

### A.4 Movimiento

| Qué | Disparador | Animación | Duración y curva | Con movimiento reducido |
|---|---|---|---|---|
| Inspector | Clic o Intro en un nodo | `translateX(24px)` → 0 y opacidad 0 → 1; el lienzo se desplaza para dejar el nodo visible | 220 ms salida; desplazamiento 320 ms ida y vuelta | Aparece; el lienzo salta a la nueva posición |
| Foco de vecinos | Puntero o foco en un nodo | Aristas propias a opacidad 1 y resto a 0,3; etiqueta de arista con fundido | 120 ms | Cambio directo |
| Arrastrar | Arrastrar un nodo | Sigue al puntero 1:1; al soltar, ajuste a la rejilla | ajuste 140 ms salida | Sin ajuste animado |
| Barra → panel del asistente | `⌘K` o clic | Escala desde la barra (origen abajo) y opacidad | 240 ms salida; cierre 180 ms | Aparece y desaparece |
| Lectura del asistente | Cada pieza leída | Contorno de acento: opacidad 0 → 1 → 0, una vez, escalonado 80 ms (máximo 8 nodos) | 600 ms en total por nodo | Un pequeño «leído» fijo junto al nodo mientras dura el paso |
| Propuesta en el lienzo | Llega la respuesta | Nodos nuevos: escala .96 → 1 y opacidad; aristas: `stroke-dashoffset`; marcas de conflicto después | 220 ms + 400 ms; conflictos con 400 ms de retraso, 160 ms | Todo dibujado de golpe |
| Grupo que se despliega | Doble clic o propuesta | Los hijos salen del centro del grupo a su sitio | 260 ms salida, escalonado 40 ms | Aparecen en su sitio |
| Cajón de archivos | «Ver archivo» | `translateY(100%)` → 0 | 280 ms salida | Aparece |
| «Capas» | `C` | Fundido cruzado del relleno y entrada de la etiqueta | 200 ms | Cambio directo |
| **Momento: el nodo confirma** | Archivo verificado | El borde pasa de discontinuo a continuo; relevo del color de éxito en el borde que vuelve al neutro | 600 ms | Borde continuo final, sin relevo |

### A.5 Tokens

| Token | Valor | Uso |
|---|---|---|
| `bg` | `#111111` | Lienzo |
| `surface` | `#1c1c1c` | Nodos, barra, paneles |
| `surface-2` (derivado: `surface` + 4 % de `ink`) | `#242424` | Nodos de la política con «Capas», filas activas. Texto secundario sobre él: 4,8:1 |
| `line` (derivado: `ink` al 12 %) | `≈ #2e2e2e` | Aristas en reposo, separadores |
| `ink` | `#f2f2f2` | Texto (16,9:1 sobre `bg`) |
| `muted` | `#8f8f8f` | Texto secundario (5,8:1 sobre `bg`, 5,3:1 sobre `surface`) |
| `accent` / `accentInk` | `#a08672` / `#111111` | Botón primario, anillo de foco, borde de propuesta (5,5:1 sobre `bg`) |
| Estados | error `#dc6868` · éxito `#39c671` · aviso `#e69419` · info `#5c8dd6` | Solo con su forma y su texto (§1.3) |
| Tipografía | Mona Sans 400/600 (texto y títulos) · Geist Mono 400 (rutas, contenido, órdenes) | Alternativas: `"Helvetica Neue", Helvetica, Arial, system-ui, …` y `ui-monospace, "SF Mono", Menlo, monospace` |
| Escala | 12 · 13 · 14 (base) · 16 · 20 | Sin títulos de pantalla grandes: el lienzo es el título |
| Espaciado | 4 · 8 · 12 · 16 · 24 · 32 | Rejilla de nodos: 8 |
| Radios | nodos 10 · controles 8 · paneles y barra 14 · etiquetas 999 | Por papel, no uno solo (S14) |
| Sombra | solo en lo que flota: `0 12px 40px rgb(0 0 0 / .5)` | Nodos sin sombra |
| Foco | anillo de 2 px en `accent` con separación de 2 px | Visible sobre `bg` y `surface` |

El tema claro equivalente queda pendiente si se elige A.

### A.6 Microcopy (directo y técnico)

| Lugar | Texto |
|---|---|
| Barra del asistente | «Pide un cambio o pregunta…» |
| Progreso | «Leyendo reviewer · 4 s» · «Comprobando seguridad de pr-security-check» · «Buscando conflictos con tus hooks» |
| Propuesta | «Propongo añadir pr-security-check y ajustar dos piezas para que no se pisen.» |
| Seguridad | «1 cosa que revisar: usa la red (api.osv.dev).» |
| Conflicto C1 | «pr-security-check y reviewer se solapan: los dos dicen «revisa diffs». P2 lo resuelve.» |
| Conflicto C2 | «fmt-on-save y prettier formatean lo mismo tras Edit o Write en Claude Code. P3 lo resuelve.» |
| Inspector de plugin | «Lo instalaste fuera de Reins. Reins lo ve, no lo gestiona.» |
| Vacío | «Aún no hay piezas. Adopta tu configuración actual o pide al asistente el primer subagente.» |
| Error del asistente | «El asistente no respondió en 120 s. No ha cambiado nada; reinténtalo.» |
| Error al aplicar | «No se aplicó: ~/.claude/settings.json cambió fuera de Reins. Compara antes de sobrescribirlo.» |
| Primer uso del asistente | «El asistente envía tu perfil (sin secretos) a Claude Code o Codex con tu cuenta. No escribe nada: tú decides.» |

### A.7 Ventana estrecha y riesgos

- Por debajo de 1100 px, el inspector y los paneles ocupan el ancho completo como hoja
  sobre el lienzo, y la barra del asistente se reduce a un botón «Asistente ⌘K».
- Riesgos: un lienzo con muchas skills se satura (mitigación: grupos plegados y lista a
  partir de 6). El fondo oscuro exige su pareja clara. Mover nodos crea estado que hay que
  guardar o descartar (pregunta abierta). Un lienzo vacío necesita el primer uso de A.3.1.

---

## Camino B · Conversación que dibuja

**Concepto:** empiezas hablando; el asistente investiga, propone y comprueba seguridad y
conflictos, y la estructura aparece a su lado solo cuando hay algo que enseñar.

Pregunta de la pantalla de entrada: **«¿Qué quieres cambiar?»**

### B.1 Marco de la ventana

- **Barra superior** (52 px, borde inferior de 1 px en `surface`): «Reins», y cuatro
  pestañas de texto: **Asistente** · Estructura · Archivos · Reglas. A la derecha, el
  selector «Personal ▾» y, solo si hay cambios guardados sin aplicar, «Aplicar 3 cambios»
  (relleno de menta). Política, Biblioteca, Variables, Adopción, Historial y Ajustes van en
  el menú del selector de perfil o en «⋯».
- **Contenido**: una sola columna centrada (720 px) en el inicio; dos zonas (conversación
  440 px + estructura) cuando hay una propuesta.
- **Menta = lo nuevo.** El acento `#a1ffcb` rellena solo lo que el asistente propone (nodos,
  líneas añadidas, el botón de aplicar). Nunca es texto, borde de campo ni foco: esos van
  en `ink`. Sobre la menta, el texto va siempre en `ink` (13,2:1). El gris secundario no se
  usa sobre la menta (4,3:1).

### B.2 Presupuesto de carga visual

| Pantalla | De entrada (grupos) | A demanda (gesto que lo revela) |
|---|---|---|
| Inicio (Asistente vacío) | 1 pestañas · 2 perfil · 3 la caja de petición (foco) · 4 tres sugerencias calculadas del estado · 5 una línea de estado («Personal · Política del equipo v1.2.0 · al día») | Qué se envía («¿Qué se envía?»), agente (selector dentro de la caja), adjuntar imagen o enlace (icono de clip) |
| Asistente trabajando | Conversación a la izquierda con el paso activo desplegado; a la derecha, solo las piezas que lee, que se van colocando | Pasos terminados (clic para desplegar), lo leído (enlace en el paso) |
| Propuesta | Izquierda: explicación, P1–P3, seguridad en una línea, 2 conflictos en una línea cada uno, «Revisar la propuesta» (primaria). Derecha: subgrafo de 6 piezas con lo nuevo en menta y dos aristas de conflicto | Informe de seguridad («Ver análisis»), diferencia de cada cambio, grafo completo («Abrir en Estructura») |
| Revisar | Archivos que cambian, con su diferencia, y «Guardar y aplicar con respaldo» | El porqué de cada línea («¿Por qué?»), capa de cada línea |
| Estructura | Grafo completo, sin marcadores salvo excepciones | Inspector (clic), capas (`C`) |
| Reglas | Las cinco secciones de reglas | Explicación de cada regla (clic en su nombre) |

### B.3 Pantallas clave

**B.3.1 Inicio.** Centrado vertical a un 40 % de la altura:

```text
¿Qué quieres cambiar en tu harness?
┌─────────────────────────────────────────────────────────────┐
│ Pide un cambio, pega un enlace o pregunta…        Claude Code ▾ │
└─────────────────────────────────────────────────────────────┘
  Revisa si mis skills se pisan   ·   ¿Qué cambia la política del equipo?   ·   Añade un subagente
Personal · Política del equipo v1.2.0 · al día
```

Las sugerencias salen del estado real (en el ejemplo, hay un grupo de skills con una
anulación y una política activa). *Vacío (primer uso, sin configuración adoptada):* la misma
caja con una sola sugerencia destacada, «Adopta mi configuración actual», y la línea «Aún no
gestionas nada con Reins».

**B.3.2 Asistente investigando, proponiendo y analizando.** Al enviar, la caja se desplaza a
la columna izquierda (momento de continuidad, B.4) y la conversación crece debajo. Los pasos
forman una línea vertical con un punto por paso:

```text
● Leyó reviewer, 2 skills, el plugin y tus hooks          Hecho · 11 s
● Propone 3 cambios                                       Propuesta
    P1  Añadir la skill pr-security-check
    P2  Acotar la descripción de reviewer
    P3  Dejar fmt-on-save solo en Codex
● Seguridad: usa la red (api.osv.dev)                     Revisar   Ver análisis
● 2 conflictos, resueltos por P2 y P3                     Ver
[Revisar la propuesta]   Descartar
```

Solo el paso activo está desplegado; los terminados quedan en una línea. A la derecha
aparece el **subgrafo**: Agente principal, reviewer, Skills (desplegado con
`pr-security-check` relleno de menta y la etiqueta «Propuesta»), Hooks (`fmt-on-save` y
`prettier` punteado). Las aristas de conflicto se dibujan en aviso con su etiqueta. Al pasar
el puntero por un paso, el subgrafo resalta sus piezas y atenúa el resto. Clic en una pieza
del subgrafo: su ficha en un globo sobre el grafo (nombre, una frase, «Ver archivo»).

**B.3.3 Revisar la propuesta (resultado sobre los archivos).** Vista completa. Arriba a la
izquierda, el subgrafo reducido a miniatura (continuidad). Debajo, los 5 archivos del §1.2,
cada uno con su diferencia ya abierta y las líneas añadidas sobre menta al 40 %
(`#d9ffea`, texto `ink` 14,6:1). A la derecha de cada bloque, «¿Por qué?» abre una frase («P2:
para que no se solape con pr-security-check»). La decisión de seguridad pendiente aparece
arriba como la única pregunta de la pantalla: «pr-security-check usa la red con
api.osv.dev» con «Permitir api.osv.dev», «Quitar el script» y «Dejar en cuarentena».
Primaria (desactivada hasta decidir): «Guardar y aplicar con respaldo». Secundaria: «Solo
guardar en el perfil».

**B.3.4 Estructura (grafo con inspección).** El grafo completo del §1.2, con la disposición
del §1.4, en un lienzo claro. El inspector es un panel derecho de 380 px. Nada flota por
encima salvo una caja pequeña abajo, «Pregunta sobre esto…», que abre el Asistente con la
pieza adjunta.

**B.3.5 Reglas del asistente.** Pestaña propia con aspecto de documento (columna de 640 px):
título «Reglas del asistente», una frase («Se envían con cada petición.») y las cinco
secciones del §1.2. Cada regla es una línea con su interruptor. «Tus reglas» es un área de
texto con dos ejemplos. Primaria: «Guardar reglas».

**B.3.6 Inspector de skill, hook, plugin y AGENTS.md.** Desde Estructura o desde un globo del
subgrafo. Mismo contenido que A.3.5, en el panel derecho. El conflicto se presenta como una
frase y un botón **«Resolver con el asistente»** (primario), que vuelve a la pestaña
Asistente con una petición ya escrita («Resuelve el conflicto entre fmt-on-save y
prettier»), coherente con «los cambios los haré con el asistente».

**B.3.7 Archivos generados.** Pestaña Archivos: a la izquierda los archivos agrupados por
cliente (Claude Code, Codex) en una lista sin recuentos; a la derecha el archivo, con un
interruptor «Vista previa de la propuesta» cuando hay una pendiente. La capa de cada línea
solo se ve al pasar el puntero (una etiqueta flotante: «Perfil · Personal»).

**B.3.8 Política frente a perfil.** Pregunta sugerida «¿Qué cambia la política del equipo?».
El asistente responde con texto breve y, a la derecha, un subgrafo partido en dos columnas,
Política y Perfil, donde las piezas que se anulan quedan una frente a otra unidas por una
arista «gana la política» (`opus` frente a `sonnet`, `pytest-skill` frente a `pytest-skill`).
Para administrar la política: selector de perfil › «Política del equipo»; la pestaña
Asistente pasa a hablar de la política («Asistente · Política del equipo»).

**B.3.9 Aplicar.** Desde Revisar o desde «Aplicar 3 cambios» en la barra. Progreso real por
archivo en la misma vista, con las filas que se marcan al verificarse. Error de deriva igual
que en A.3.8, con la acción «Comparar» como primaria.

### B.4 Movimiento

| Qué | Disparador | Animación | Duración y curva | Con movimiento reducido |
|---|---|---|---|---|
| Caja de petición: del centro a la columna | Enviar la primera petición | FLIP de la caja (posición y tamaño); la zona derecha entra con fundido 120 ms después | 360 ms salida; zona derecha 240 ms | Cambio de disposición directo |
| Paso que se despliega o pliega | Paso activo o clic | `grid-template-rows: 0fr → 1fr` y opacidad del contenido; la marca de «Hecho» se traza | 220 ms; marca 200 ms | Desplegado o plegado sin transición |
| **Momento: progreso honesto** | Cada pieza leída | El texto del paso cambia a lo que lee realmente y la pieza se coloca en el subgrafo con escala .96 → 1 | 180 ms por pieza | El texto del paso actual y el subgrafo final |
| Menta que entra | Llega la propuesta | La menta rellena los nodos propuestos de izquierda a derecha con `clip-path: inset(0 100% 0 0) → inset(0)` | 360 ms salida | Relleno completo |
| Aristas de conflicto | Tras la menta | `stroke-dashoffset` | 300 ms | Dibujadas |
| Paso → piezas | Puntero sobre un paso | Las piezas ajenas al paso bajan a 0,4 de opacidad | 180 ms | Cambio directo |
| Asistente → Revisar | «Revisar la propuesta» | El subgrafo se reduce a miniatura arriba a la izquierda (elemento compartido); los archivos suben 16 px con fundido | 320 ms | Corte directo |
| Pestañas | Cambio de pestaña | Fundido del contenido, sin desplazamiento | 150 ms | Corte directo |

### B.5 Tokens

| Token | Valor | Uso |
|---|---|---|
| `bg` | `#ffffff` | Fondo |
| `surface` | `#f3f3f3` | Caja de petición, mensajes del usuario, nodos |
| `ink` | `#232323` | Texto, bordes de campo, foco (15,7:1) |
| `muted` | `#6e6e6e` | Secundario (5,1:1 sobre `bg`, 4,6:1 sobre `surface`; nunca sobre menta) |
| `accent` / `accentInk` | `#a1ffcb` / `#232323` | Relleno de lo propuesto y botón de aplicar. No es texto ni borde |
| `mint-soft` (derivado: menta al 40 % sobre blanco) | `#d9ffea` | Líneas añadidas en las diferencias |
| Campo oscuro | `#232323` / `#ffffff` | Solo el globo de atajos y la notificación de «Aplicado» |
| Estados | error `#c42e2e` · éxito `#227543` · aviso `#915d10` · info `#2e66ba` | Con su forma y su texto |
| Tipografía | Outfit 400/600 · DM Mono 400 | Alternativas: `"Avenir Next", Futura, "Century Gothic", system-ui, …` y `ui-monospace, "SF Mono", Menlo, monospace` |
| Escala | 13 · 15 (base de la conversación) · 17 · 24 (pregunta de inicio) | La conversación se lee a 15 px |
| Espaciado | 4 · 8 · 12 · 16 · 24 · 40 · 64 | Mucho aire vertical en el inicio |
| Radios | caja de petición 16 · mensajes 12 · nodos 12 · etiquetas 6 · botones 10 | — |
| Sombra | ninguna salvo los globos: `0 6px 24px rgb(0 0 0 / .08)` | — |
| Foco | anillo de 2 px en `ink` con separación de 2 px | La menta nunca es foco |

### B.6 Microcopy (cercano, de oficio)

| Lugar | Texto |
|---|---|
| Inicio | «¿Qué quieres cambiar en tu harness?» · caja: «Pide un cambio, pega un enlace o pregunta…» |
| Sugerencias | «Revisa si mis skills se pisan» · «¿Qué cambia la política del equipo?» · «Añade un subagente» |
| Pasos | «Leyó reviewer, 2 skills, el plugin y tus hooks» · «Propone 3 cambios» · «Seguridad: usa la red (api.osv.dev)» · «2 conflictos, resueltos por P2 y P3» |
| Explicación | «Te propongo añadir pr-security-check y tocar dos cosas para que no choque con reviewer ni con tu hook de formato.» |
| Decisión de seguridad | «pr-security-check consulta api.osv.dev. ¿Lo permites?» |
| Vacío | «Cuéntale qué quieres cambiar. Antes de proponer nada revisará tus skills, hooks e instrucciones.» |
| Error | «El asistente no respondió en 120 s. Tu harness no ha cambiado: reinténtalo o acorta la petición.» |
| Aplicado | «Listo. Respaldo guardado; puedes revertirlo en Historial.» |

### B.7 Ventana estrecha y riesgos

- Por debajo de 1100 px, conversación y subgrafo se apilan y el subgrafo se pliega tras
  «Ver en la estructura».
- Riesgos: quien quiere mirar antes de pedir tiene que ir a Estructura. La experiencia
  depende del tiempo de respuesta (hasta 120 s) y de la calidad del agente. Si el agente
  falla, el producto parece vacío. La menta solo funciona si se reserva para lo nuevo.

---

## Camino C · Capas

**Concepto:** Reins como un espacio en tres alturas (capas, piezas y archivo) que recorres
acercándote y alejándote; el asistente acompaña en un carril que sabe dónde estás.

Pregunta de la pantalla de entrada: **«¿Qué capa aporta qué, y cuál gana?»**

### C.1 Marco de la ventana

- **Carril lateral** (200 px, `surface`): «Reins», selector «Personal ▾» y cuatro destinos
  de texto: **Capas** · Archivos · Biblioteca · Cambios. Abajo, «Asistente ⌘J» y «Reglas».
  Variables, Adopción, Historial y Ajustes van en «⋯» al pie.
- **Miga de altura** arriba del contenido: «Capas / Perfil Personal / reviewer», que hace
  también de botón para alejarse. `Esc` sube una altura.
- **Campos de color por capa** (siempre con su nombre escrito): Política = salvia `#cfd3cb`,
  Perfil = arena `#e6dccd`, Configuración efectiva = cielo `#c3d7e5` (el fondo), archivos
  sobre papel (`#f6f9fb`, derivado). Rosa y melocotón del catálogo no se usan: tres campos
  bastan.
- **Carril del asistente** (380 px, derecha, plegado por defecto): al abrirse dice dónde
  está («Estás en: Perfil Personal») y propone en esa altura.

### C.2 Presupuesto de carga visual

| Altura o pantalla | De entrada (grupos) | A demanda (gesto que lo revela) |
|---|---|---|
| Altura 1 · Capas | 1 carril · 2 miga · 3 Política (campo salvia: nombre, versión y una frase) · 4 Perfil (campo arena) · 5 Configuración efectiva · 6 Claude Code y Codex · 7 «Revisar y aplicar» si hay cambios. Una sola línea de diferencia entre capas: «La política gana en 2 valores» | Qué fluye por cada unión (puntero sobre la unión), entrar en una capa (clic) |
| Altura 2 · Piezas de una capa | El grafo de la capa en su campo de color, sin marcadores salvo excepciones | Inspector ligero (puntero: una frase), entrar en la pieza (clic) |
| Altura 3 · Pieza | Editor de la pieza a la izquierda y su archivo a la derecha (papel), y el conflicto en una línea si existe | Diferencia frente al disco, «¿De dónde sale?», historial |
| Asistente (carril) | Petición y respuesta de la altura actual; las propuestas se dibujan en la vista | Pasos, informe de seguridad |
| Cambios | Lista de archivos por cliente y «Aplicar con respaldo» | Diferencia de cada archivo |

### C.3 Pantallas clave

**C.3.1 Inicio (altura 1).** Las capas en fila horizontal, centradas verticalmente:

```text
┌ Política del equipo ┐
│ v1.2.0              │──┐
│ Fija opus y context7│  │      ┌ Configuración efectiva ┐      ┌ Claude Code ┐
└─────────────────────┘  ├────▶ │ Lo que recibe cada     │ ───▶ │ 2.1.332     │
┌ Perfil Personal ────┐  │      │ cliente                │      └─────────────┘
│ Tus preferencias    │──┘      └────────────────────────┘ ───▶ ┌ Codex       ┐
└─────────────────────┘                                          │ 0.172.0     │
                                                                 └─────────────┘
                       La política gana en 2 valores · Ver cuáles
```

Las tarjetas de capa miden 280 × 160 px, sin listas dentro: nombre, una frase y, como mucho,
un estado excepcional. *Momento (vacío que enseña):* sin política importada, la tarjeta de
Política es un hueco con borde discontinuo: «Sin política del equipo: todo sale de tu
perfil.» con «Importar .reins». Desaparece al importar.

**C.3.2 Grafo de la estructura con inspección (altura 2).** Clic en «Configuración
efectiva»: la tarjeta crece hasta llenar el contenido (zoom, C.4) y enseña el grafo del §1.2
sobre cielo. Sobre el campo de cielo, cada nodo lleva una franja fina en la parte superior
con el color de su capa de origen y su nombre en 11 px. Es la única procedencia visible,
porque responde a la pregunta de esta capa. Puntero sobre un nodo: un globo con una frase.
Clic: altura 3. En «Perfil Personal», el grafo enseña solo las piezas del perfil sobre
arena; las anuladas (`sonnet`, `pytest-skill`) quedan semitransparentes con «Gana la
política».

**C.3.3 Pieza (altura 3): editor e inspector con conflictos.** Clic en `reviewer`: el nodo
crece hasta ocupar la vista partida, con el formulario a la izquierda (descripción,
instrucciones y modelo por cliente, lo esencial de `docs/spec/13`) y, a la derecha, sobre
papel, `~/.claude/agents/reviewer.md` y una pestaña para `~/.codex/agents/reviewer.toml`.
Con conflicto:

- *Skill `pr-security-check`:* banda de una línea sobre el formulario: «Puede solaparse con
  reviewer» y «Ver las dos» (las dos descripciones una frente a otra).
- *Hook `fmt-on-save`:* «Mismo evento y matcher que prettier (no gestionado)», con «Dejar
  solo en Codex».
- *Plugin `codex-plugin-cc`:* altura 3 de solo lectura con «Reins lo ve, no lo gestiona».
- *Instrucciones:* el bloque del §1.2; en esta altura sí se ve la capa por línea, porque
  la pregunta de la pantalla es «¿quién dice qué?». La línea 4 lleva «Contradice a la
  política».

**C.3.4 Asistente investigando, proponiendo y analizando.** `⌘J` abre el carril derecho.
Petición del §1.2 desde la altura 1:

- El carril muestra el progreso real («Leyendo tus hooks · 6 s»).
- La vista principal dibuja el resultado **en la altura actual**. En la altura 1, la tarjeta
  Perfil Personal recibe una marca «3 cambios propuestos» y la unión Perfil → Efectiva se
  dibuja discontinua. Clic en la marca → zoom a la altura 2 del perfil, donde
  `pr-security-check` aparece con borde discontinuo en `accent` y «Propuesta», y las aristas
  de conflicto se ven con su etiqueta.
- Seguridad: una línea en el carril con «Ver análisis» (el informe del §1.2 se abre en el
  carril, plegado por bloques) y la decisión con sus tres botones.
- Primaria del carril: «Guardar en el perfil»; después, «Revisar y aplicar».

**C.3.5 Reglas del asistente.** Desde «Reglas» en el carril lateral: altura propia con dos
columnas de tarjetas sobre cielo: a la izquierda **Tus reglas** (arena) y a la derecha
**Reglas de la política** (salvia). Hoy esta segunda columna enseña solo las garantías de
Reins; está así para responder a la pregunta abierta sobre reglas fijadas por la política.
Cada sección del §1.2 es una tarjeta con sus interruptores.

**C.3.6 Archivos generados.** Destino «Archivos»: altura propia con los dos clientes como
dos columnas sobre papel (Claude Code | Codex) y sus archivos como lista. Clic → el archivo
abierto. Con una propuesta pendiente, «Vista previa de la propuesta» está activada por
defecto y las líneas cambiadas se marcan. «¿De dónde sale?» en una línea lleva a la altura 3
de la pieza correspondiente (zoom inverso: del archivo a la pieza).

**C.3.7 Política frente a perfil.** Es la altura 1: las dos capas una sobre otra con su
unión. «Ver cuáles» abre bajo la fila una comparación de dos columnas (Política | Perfil)
solo con los 2 valores en choque: modelo de Claude Code (`opus` frente a `sonnet`) y
`pytest-skill` (la de la política frente a la del perfil). Para editar la política: clic en
su tarjeta → altura 2 sobre salvia, con «v1.2.0» y «Historial» en la cabecera de la altura.

**C.3.8 Aplicar.** Destino «Cambios» o «Revisar y aplicar»: lista de los 5 archivos agrupada
por cliente, cada uno plegado con su verbo. Clic → diferencia. «Aplicar con respaldo» abajo a
la derecha. Progreso por archivo. Al terminar, la vista vuelve a la altura 1 y la unión
Perfil → Efectiva deja de ser discontinua. Error de deriva como en A.3.8.

### C.4 Movimiento

| Qué | Disparador | Animación | Duración y curva | Con movimiento reducido |
|---|---|---|---|---|
| Acercarse (1 → 2) | Clic en una capa | FLIP de la tarjeta hasta el contenido completo; el campo de color se conserva como fondo; las otras tarjetas se desvanecen; el grafo aparece con fundido después de 200 ms | 420 ms `cubic-bezier(.3,.7,.1,1)`; otras 160 ms; grafo 200 ms | Corte directo con la miga actualizada |
| Alejarse | `Esc` o miga | Inverso | 360 ms | Corte directo |
| Acercarse (2 → 3) | Clic en una pieza | El nodo crece hasta la vista partida; el grafo retrocede (escala .96, opacidad .4) y desaparece | 360 ms | Corte directo |
| Unión entre capas | Puntero sobre la unión | Un trazo discontinuo recorre la unión una vez en el sentido Política/Perfil → Efectiva y aparece su etiqueta | 600 ms, una vez | Etiqueta sin trazo |
| Carril del asistente | `⌘J` | `translateX(100%)` → 0; el contenido se estrecha sin animar su disposición | 260 ms | Aparece |
| Contexto del carril | Cambio de altura | Fundido cruzado de «Estás en: …» | 150 ms | Cambio directo |
| Propuesta en la vista | Llega la respuesta | Marca en la tarjeta (escala .9 → 1) y unión discontinua que se dibuja | 200 ms + 400 ms | Marca y unión finales |
| **Momento: vacío que enseña** | Importar la política | El hueco discontinuo se rellena con el campo salvia desde el centro (`clip-path: circle`) | 360 ms | Tarjeta final |

Límite: como máximo un zoom por acción. Nunca se encadenan dos alturas en una animación.

### C.5 Tokens

| Token | Valor | Uso |
|---|---|---|
| `bg` | `#c3d7e5` (cielo) | Fondo y campo de la configuración efectiva |
| `surface` | `#d0e0eb` | Carril lateral, controles |
| Campo Política | `#cfd3cb` (salvia, del catálogo) | Tarjeta y altura 2 de la política. Estados sobre él ≥ 4,9:1 |
| Campo Perfil | `#e6dccd` (arena, del catálogo) | Tarjeta y altura 2 del perfil |
| `paper` (derivado) | `#f6f9fb` | Archivos y editores (texto 17,4:1) |
| `ink` | `#141414` | Texto (12,4:1 sobre cielo) |
| `muted` | `#4a5068` | Secundario (5,2:1 o más sobre cualquier campo) |
| `accent` / `accentInk` | `#0f5257` / `#ffffff` | Botón primario, foco, borde de propuesta (6,0:1 sobre cielo) |
| Estados | error `#a12626` · éxito `#1c6138` · aviso `#754b0d` · info `#265499` | ≥ 4,9:1 sobre los tres campos; con forma y texto |
| Tipografía | Instrument Sans 400/600 (eje de anchura 75–100) · DM Mono 400 | Alternativas: `"Helvetica Neue", Helvetica, Arial, system-ui, …` y `ui-monospace, "SF Mono", Menlo, monospace` |
| Escala | 12 · 14 (base) · 16 · 22 (nombre de capa en altura 1) | Rutas largas con anchura 85 |
| Espaciado | 4 · 8 · 12 · 16 · 24 · 32 · 48 | — |
| Radios | tarjetas de capa 20 · nodos 12 · controles 8 · papel 6 | El radio crece con la altura: lo grande es más redondo |
| Sombra | solo en la tarjeta que se acerca durante el zoom: `0 16px 48px rgb(20 20 20 / .12)` | — |
| Foco | anillo de 2 px en `accent` con separación de 2 px | — |

### C.6 Microcopy (institucional y claro)

| Lugar | Texto |
|---|---|
| Altura 1 | «Política del equipo · v1.2.0 · Fija opus y context7» · «Perfil Personal · Tus preferencias» · «Configuración efectiva · Lo que recibe cada cliente» |
| Diferencia entre capas | «La política gana en 2 valores.» |
| Carril | «Estás en: Perfil Personal» · «Leyendo tus hooks · 6 s» |
| Propuesta | «3 cambios propuestos en Perfil Personal.» |
| Conflicto | «Puede solaparse con reviewer.» · «Mismo evento y matcher que prettier (no gestionado).» |
| Vacío | «Sin política del equipo: todo sale de tu perfil. Importa un .reins si tu organización tiene una.» |
| Error de versión | «La versión 1.1.0 es anterior a la activa (1.2.0). Impórtala solo si quieres volver atrás.» |
| Aplicado | «Aplicado. El respaldo queda en Historial.» |

### C.7 Ventana estrecha y riesgos

- Por debajo de 1100 px, las capas de la altura 1 se apilan en vertical (Política, Perfil,
  Efectiva, clientes) y el carril del asistente pasa a hoja.
- Riesgos: el zoom marea si se abusa (mitigación: un zoom por acción y corte directo con
  movimiento reducido). Es el camino más caro de construir: tres alturas con transiciones
  compartidas. El fondo pastel es inusual en herramientas técnicas, y los campos de color
  solo funcionan si llevan siempre su nombre.

---

## 2. Comparación y recomendación

| | A · Lienzo | B · Conversación que dibuja | C · Capas |
|---|---|---|---|
| Qué ves al abrir | La estructura entera | Una pregunta | Las capas y quién gana |
| Papel del asistente | Barra flotante que dibuja en el lienzo | Protagonista; el grafo le acompaña | Carril contextual que dibuja en la altura actual |
| Papel del grafo | Pantalla principal | Aparece con cada propuesta y vive en Estructura | Altura 2 de cada capa |
| Política frente a perfil | Alternar «Capas» | Una pregunta al asistente y un subgrafo partido | Es la pantalla de inicio |
| Carga de la primera vista | 6 grupos | 5 grupos | 7 grupos |
| Coste de construcción | Medio | Medio-bajo | Alto |
| Riesgo principal | Saturación con muchas piezas | Todo depende del agente | Mareo y coste |

**Recomendado: A · Lienzo.** Es el que mejor responde a «mi centro de configuración» con
«la visual gráfica de la estructura»: abre en el grafo, que se mueve y se inspecciona, y el
asistente está a una tecla y dibuja sus propuestas, la seguridad y los conflictos sobre el
mismo lienzo, sin cambiar de vista. B es el más limpio y el que mejor sirve a «los cambios
los haré con el asistente», pero esconde la estructura hasta que la pides. C es el
atrevido: el más claro para separar política y perfil, y el más caro. Mezclas razonables: A
con el inicio por petición de B (el lienzo detrás, atenuado, y la caja de petición delante
el primer segundo), o A con la altura 1 de C como vista «Capas».

## 3. Criterios para comprobar la maqueta elegida

Ids de `ui-design/references/visual-acceptance.md`, en 1440, 1024 y 768 px (escritorio):

| Id | Qué se comprueba en esta maqueta |
|---|---|
| `overflow` | Sin desplazamiento horizontal con el inspector, el asistente o los archivos abiertos |
| `collide` | Nodos, etiquetas de aristas y paneles no se solapan en la disposición automática |
| `empty-visual` | El grafo nunca queda vacío sin su estado de primer uso |
| `target-size` | Controles del lienzo, nodos y botones ≥ 24 × 24 px |
| `contrast` | Valores de los tokens; en B, nada de `muted` sobre menta |
| `focus` | Recorrido con teclado del §1.4 y anillo visible en nodos, botones y campos |
| `reduced-motion` | Con la preferencia emulada, cada transición de A.4, B.4 o C.4 muestra su estado final |
| `copy-tells` | Títulos, vacíos y errores sin señales de texto generado |
| `real-content` | Pie «Datos de ejemplo» presente; ninguna cifra de uso ni persona inventada |

Propios de esta ronda (para el charter del navegador):

- **Carga de entrada:** en la primera vista, una acción primaria y como mucho siete grupos
  (contar en la captura de 1440).
- **A demanda:** la procedencia, las rutas completas y los estados «al día» no se ven sin un
  gesto en las pantallas de entrada.
- **Flujo del asistente:** de la petición a «Aplicar con respaldo» sin salir de la
  maqueta, con la propuesta visible en el grafo y en los archivos.

## 4. Preguntas abiertas

1. ¿Con qué debe abrirse Reins cada día: el lienzo (A), una petición al asistente (B) o las
   capas (C)?
2. ¿Las posiciones de los nodos que mueves se guardan por perfil, o el grafo vuelve siempre
   a su orden automático?
3. ¿Puede la política corporativa fijar reglas del asistente que la persona no puede quitar?
