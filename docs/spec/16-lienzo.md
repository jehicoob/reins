# 16 · Lienzo de la estructura

Pregunta que responde: ¿cómo se ve, se recorre y se ordena la estructura del harness
(política, perfil y lo que recibe cada cliente) sin saturar la pantalla?

Sustituye al «Mapa» de `14-mapa-y-pruebas.md` (React Flow se retira). «Probar» y la
comparación con lo cargado siguen como allí. Diseño aprobado: camino A «Lienzo»
(`docs/design/proposals/2026-12-01-explorar-rediseno-reins-r2.md`, sección «Elección»).

## Qué se dibuja

El lienzo se calcula en la interfaz a partir de la configuración efectiva (`Status.effective`)
y de los conflictos (`17-conflictos.md`). No hay un modelo de grafo en el núcleo: los
datos ya existen y así no se duplican.

| Nodo | Origen de los datos | Etiqueta | Línea secundaria |
|---|---|---|---|
| Agente principal | `orchestrator` | «Agente principal» | modelo por cliente |
| Instrucciones | `instructions` e `instructions_files` | «Instrucciones» | solo si hay conflicto |
| Subagente | `agents[]` | nombre | «Subagente» |
| Grupo de skills | `skills[]` | «Skills · n» | nada |
| Grupo de hooks | `hooks[]` | «Hooks · n» | nada |
| Servidor MCP | `mcp[]` | nombre | transporte |
| Plugin | plugins detectados en el inventario | nombre | «No gestionado» |
| Pieza fuera de Reins | inventario de cada cliente con propietario externo (subagentes, MCP, skills) y eventos con hooks que Reins no gestiona | nombre o evento | «Fuera de Reins» |

Lo que hay instalado en un cliente sin pasar por Reins también se dibuja: forma parte de lo
que el agente recibe. Se ve con borde discontinuo y la línea «Fuera de Reins»; no se edita
desde el lienzo. Su ficha dice en qué cliente y en qué archivo está, y ofrece adoptarlo.

Las aristas unen el agente principal con lo que recibe. Cada arista tiene una frase que
explica la relación («Delega cuando…», «Puede usar», «Se ejecuta tras Edit o Write») y
que solo aparece a demanda (puntero o foco), nunca todas a la vez.

## Carga visual

- De entrada: el grafo, el perfil activo, el filtro de cliente, la barra del asistente y
  el menú «⋯». Sin paneles abiertos.
- Solo se marcan las **excepciones**: conflictos (triángulo y texto), «Gana la política»,
  «Propuesta», «Cambió fuera de Reins». Lo que está al día no lleva marca.
- La procedencia (política o perfil), las rutas y los archivos se ven en la vista de pieza o en
  el modo «Capas», no en los nodos.

## Interacción

- Arrastrar nodos con ratón; con teclado, ⌥ + flechas mueve 8 px. Ajuste a una rejilla de
  8 px. Las aristas siguen al nodo.
- Zoom (⌘+ / ⌘− / ⌘0 y rueda con ⌘) y desplazamiento arrastrando el fondo.
- Tab entra por el agente principal; las flechas recorren los vecinos; Intro (o un clic) abre
  la **vista de la pieza** (`20-vista-pieza.md`; en un grupo, además lo despliega); Esc la
  cierra y devuelve el foco al nodo.
- «Ordenar» (tecla O) recoloca con la disposición por filas y columnas, con transición.
- Filtro «Ambos / Claude Code / Codex»: con un cliente elegido, el lienzo enseña lo que
  recibe ese cliente. Lo que no se instala en él (por `providers` o porque solo está
  instalado fuera de Reins en el otro) baja al 30 % de opacidad; el agente principal muestra
  solo el modelo de ese cliente (con «Ambos», uno por línea); los grupos cuentan solo sus
  piezas para ese cliente; la ficha muestra solo su valor; y una línea de estado resume lo
  que recibe (subagentes, MCP, skills y eventos con hooks, y cuántos están fuera de Reins).
- «Ver como lista» (tecla L): la misma estructura como árbol accesible (`role=tree`).
- «Capas» (tecla C): separa lo que viene de la política y del perfil en dos franjas.

## Posiciones guardadas por perfil

Las posiciones que el usuario mueve se guardan por perfil en
`~/.config/reins/profiles/<id>/canvas.json` (la política, en
`~/.config/reins/corporate/canvas.json`). Es estado de la interfaz, no configuración: no
viaja en las exportaciones ni afecta a lo que se aplica.

```json
{ "version": 1, "nodes": { "agent:reviewer": { "x": 320, "y": 480 } } }
```

- Los identificadores son `<tipo>:<nombre>` (`main`, `instructions`, `agent:<n>`,
  `skills`, `hooks`, `mcp:<n>`, `plugin:<n>`).
- Un nodo sin posición guardada usa la disposición por filas.
- «Ordenar» borra las posiciones guardadas del perfil.
- Un archivo dañado se ignora (se usa la disposición por filas) y se reescribe al mover.

## Movimiento

Las transiciones siguen `DESIGN.md` (sección Movimiento). Con `prefers-reduced-motion`
todo aparece en su estado final, sin transiciones.
