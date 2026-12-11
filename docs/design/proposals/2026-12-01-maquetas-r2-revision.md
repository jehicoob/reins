# Revisión independiente de las maquetas de la ronda 2

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

- **Fecha:** 2026-12-01
- **Operación:** `critique` (skill `ui-design`), con la lista «Carga visual» de
  `references/explore/review-checklist.md` y la lista de rechazos de `ui-slop-guard`.
- **Qué se revisó:** `2026-12-01-maqueta-rediseno-reins-r2-A.html`, `-B.html` y `-C.html`,
  sus capturas `-1440.png` y `-1024.png`, y la especificación
  `2026-12-01-explorar-rediseno-reins-r2-caminos.md`. Como contraste, las capturas
  `2026-11-30-maqueta-rediseno-reins-*-1440.png` de la ronda rechazada.
- **Estado:** revisión de una sola ronda. No modifica las maquetas.

## Cómo se obtuvo la evidencia

Cada maqueta se abrió en `chrome-headless-shell` (Chromium 1248) a 1440 × 900, y A y B
también a 1024 × 768, con un perfil temporal que ya se ha borrado. Se recorrió con eventos
reales de ratón y teclado mediante CDP:

| Maqueta | Recorrido observado |
|---|---|
| A | Inicio → puntero sobre el agente principal → arrastrar `reviewer` → abrir el asistente → petición de ejemplo → investigando → propuesta → análisis → «Permitir api.osv.dev» → guardar → «Aplicar 3 cambios» → aplicando → aplicado. A 1024: propuesta |
| B | Inicio → petición → investigando → propuesta → puntero sobre P1 → «Revisar la propuesta» → permitir → «Guardar y aplicar con respaldo» → aplicado → Estructura → arrastrar `reviewer` → inspector de `reviewer` y de Hooks → intento de arrastre en el subgrafo. A 1024: propuesta |
| C | Inicio (altura 1) → «Configuración efectiva» (altura 2) → arrastrar `reviewer` → asistente → petición → propuesta en altura 1 → «3 cambios propuestos» (altura 2 del perfil) → análisis → permitir → guardar → Cambios → aplicando → aplicado. Altura 3 del agente principal |

La consola no registró errores ni excepciones en ninguna de las tres.

**Límites.** No se observaron los estados vacío ni de error, la pantalla de reglas, la
vista de lista ni el tema con movimiento reducido. El movimiento reducido solo se comprobó
en el código: las tres tienen una rama `prefers-reduced-motion`, no usan `transition: all`
y no tienen animaciones `infinite`. Las fuentes elegidas (Mona Sans, Outfit e Instrument
Sans) no se cargan: todo lo observado usa las alternativas del sistema. Las animaciones se
vieron en fotogramas sueltos, no como vídeo, así que su ritmo no está evaluado. Nada de
esto es una prueba E2E ni un análisis de accesibilidad completo.

## Veredicto general

Las tres maquetas resuelven la queja de la ronda 1. Frente a la tabla de la ronda rechazada
(columnas de origen, chips de capa, estados en cada fila y un panel de ayuda fijo), las tres
pantallas de entrada tienen un foco y casi nada de texto. En los pasos de propuesta y
revisión reaparece algo de densidad, sobre todo en C. No hay ningún hallazgo que impida
enseñárselas al usuario. Hay dos graves que conviene corregir antes, o enseñar diciendo que
se corregirán: la explosión de etiquetas de C y que en B el grafo no se pueda tocar mientras
el asistente trabaja.

## Respuesta a los criterios, por maqueta

### A · Lienzo

- **¿Saturada en algún paso?** No en la entrada ni en el inspector. En la propuesta, la
  columna derecha acumula seis nodos hijos y una etiqueta de conflicto en unos 270 px de
  alto. Sigue siendo legible gracias a que el resto del lienzo baja al 30 %.
- **¿Se entiende en 5 segundos?** Sí. Se ve un grafo, dos avisos («Conflicto» en
  Instrucciones y en Hooks) y una única barra «Pide un cambio o pregunta…».
- **¿Grafo interactivo y agradable?** Sí, es el más completo. Al pasar el puntero se
  iluminan las aristas propias, los nodos se arrastran y las aristas los siguen, el
  inspector es flotante y el zoom funciona. El asistente dibuja sus propuestas sobre el
  mismo lienzo.
- **¿El movimiento aporta?** Sí. El contorno de lectura en los nodos que lee el asistente y
  la confirmación de los nodos tras aplicar explican lo que pasa. No hay nada en bucle.
- **¿Cumple lo pedido?** Es la que mejor cubre el grafo como centro, el asistente encima,
  la trazabilidad a demanda, los conflictos visibles, mover e inspeccionar, y aplicar con
  respaldo.

### B · Conversación que dibuja

- **¿Saturada en algún paso?** La entrada es la más limpia de las tres. En «Revisar la
  propuesta», las cinco diferencias aparecen abiertas a la vez: unos 1100 px de código.
  Es denso, pero es el paso en que toca leer código, y la única pregunta («¿Lo permites?»)
  está arriba.
- **¿Se entiende en 5 segundos?** Sí. Se lee una pregunta, se ve una caja de texto y hay
  tres sugerencias.
- **¿Grafo interactivo y agradable?** Solo a medias. El subgrafo que acompaña a la
  conversación resalta piezas cuando el puntero pasa por un paso, pero sus nodos no se
  arrastran ni se inspeccionan. El grafo completo, con arrastre e inspector, está en la
  pestaña Estructura.
- **¿El movimiento aporta?** Sí. La caja de petición pasa del centro a la columna, las
  piezas se colocan mientras el asistente lee y la menta rellena lo nuevo. Es la única que
  usa `startViewTransition`.
- **¿Cumple lo pedido?** Cumple muy bien lo del asistente central que investiga, propone y
  analiza. El grafo «tipo LangGraph», mover e inspeccionar, quedan como algo secundario.

### C · Capas

- **¿Saturada en algún paso?** Sí, en la altura 2 con la propuesta. Hay catorce nodos, cada
  uno con su franja de capa. Al enfocar un nodo aparecen a la vez todas sus etiquetas de
  arista. Además, el carril del asistente es el más cargado de las tres (P1–P3, tres
  botones de seguridad, dos conflictos en frases de dos líneas, tres acciones y la caja de
  texto).
- **¿Se entiende en 5 segundos?** Más o menos. Se entiende qué es (de dónde sale la
  configuración), pero no qué hacer. No hay acción primaria en el contenido y nada indica
  que las tarjetas se puedan pulsar para entrar.
- **¿Grafo interactivo y agradable?** Sí, a un clic de distancia. Hay arrastre, globos al
  pasar el puntero y zoom entre alturas. El arranque no es un grafo, sino un diagrama de
  cinco cajas.
- **¿El movimiento aporta?** El zoom entre alturas explica bien dónde se está. Hay un
  riesgo de mareo que la especificación limita a un zoom por acción.
- **¿Cumple lo pedido?** Responde mejor que ninguna a «corporativo frente a personal» y
  a la trazabilidad, pero pide más pasos para llegar al grafo y la propuesta queda
  partida entre la marca de la altura 1 y la altura 2.

## Hallazgos

### Graves

| # | Maqueta | Dónde | Qué se ve | Corrección |
|---|---|---|---|---|
| G1 | C | Altura 2 «Perfil Personal», tras pulsar «3 cambios propuestos» | El foco queda en «Agente principal» y se muestran a la vez sus ocho etiquetas de arista. «Delega cuando…» sale tres veces superpuesta, «Anulado: la política fija opus» tapa el nombre del nodo, y además aparece un globo negro. Es justo la saturación que el usuario rechazó | Mostrar solo la etiqueta de la arista bajo el puntero o el foco (regla 1.4) y, al enfocar un nodo, iluminar sus aristas sin etiquetas. Tras el zoom, poner el foco en la pieza propuesta, no en el agente principal |
| G2 | B | Pestaña Asistente, subgrafo «Lo que toca la propuesta» | Arrastrar `reviewer` no lo mueve, y pulsar una pieza no abre ninguna ficha (B.3.2 pide un globo con «Ver archivo»). El grafo que se ve mientras se trabaja es una ilustración. Lo interactivo queda en otra pestaña | Hacer que el subgrafo comparta el comportamiento del lienzo de Estructura: arrastre, ficha al pulsar y «Abrir en Estructura» con la misma disposición |

### Medios

| # | Maqueta | Dónde | Qué se ve | Corrección |
|---|---|---|---|---|
| M1 | A | Propuesta a 1024 × 768 | La hoja del asistente solo enseña P1–P3. Las líneas de seguridad y de conflictos quedan por debajo del borde del cuerpo, que se desplaza (348 px de contenido en 245 visibles) sin ninguna señal. «Guardar en el perfil» está desactivado y remite a un análisis que no se ve | Por debajo de 1100 px, poner primero el veredicto de seguridad y los conflictos, o plegar P1–P3 en una línea («3 cambios · Ver»), para que la decisión que bloquea quede a la vista |
| M2 | A | Propuesta, lienzo | La arista de conflicto `reviewer` ↔ `pr-security-check` es un trazado ortogonal que rodea medio lienzo, con la etiqueta «Se solapan» lejos de las dos piezas. La etiqueta «Mismo evento» queda entre `fmt-on-save` y `prettier` y parece otro nodo | Dibujarla como una curva corta (regla 1.4) con la etiqueta en el punto medio real, y sacar «Mismo evento» al lado de la pareja de hooks, no entre ellos |
| M3 | C | Inicio (altura 1) | No hay acción primaria en el contenido. Las tarjetas de capa no tienen ninguna señal de que se puedan pulsar, ni cursor visible en la captura, ni texto. El grafo, que es lo que pidió el usuario, está a un clic que nada sugiere | Añadir «Ver piezas» en cada tarjeta, o un aviso de una línea, y dar a la tarjeta efectiva un estado de puntero claro |
| M4 | C | Altura 2 «Configuración efectiva» | Los diez nodos llevan una franja de procedencia («Política · Perfil», «Perfil · Ajeno»…). Es justo la procedencia por elemento que la ronda 1 convirtió en regla 1.1.3. La especificación la justifica, pero visualmente vuelve el recuento de chips | Mostrar la franja solo con «Capas» activo o al pasar el puntero, y dejar de entrada solo las excepciones |
| M5 | C | Carril del asistente con la propuesta | Es el panel más denso: tres botones de decisión de seguridad visibles antes de abrir el análisis, conflictos en frases de dos líneas y tres acciones. Llena los 581 px del cuerpo | Plegar los conflictos en una línea («2 conflictos, resueltos por P2 y P3 · Ver»), como en A y B, y mostrar los botones de seguridad dentro de «Ver análisis» |
| M6 | C | Altura 3 de «Agente principal» | Encima del título aparece el antetítulo «Configuración efectiva» pegado al marco de foco, mientras la miga dice «Perfil Personal». El archivo que se previsualiza es la diferencia de los hooks (P3), que no es de esa pieza | Quitar el antetítulo (S06) o hacerlo coincidir con la miga, y previsualizar solo lo que cambia en la pieza abierta |
| M7 | B | Estructura, inspector de «Hooks · 2» | El nodo dice «Conflicto», pero el inspector solo lista los dos hooks: no menciona el conflicto ni ofrece «Resolver con el asistente» (B.3.6) | Añadir la frase del conflicto C2 y el botón primario «Resolver con el asistente» |
| M8 | C | Cambios, durante «Aplicando…» | El carril del asistente sigue diciendo «Guardado en el perfil. Aún no se ha escrito ningún archivo.» mientras las filas ya marcan «Verificado». Contradice la regla de honestidad de estados del `AGENTS.md` | Actualizar el carril con el progreso, o con «Aplicando…», en cuanto empieza la escritura |

### Menores

| # | Maqueta | Dónde | Qué se ve | Corrección |
|---|---|---|---|---|
| m1 | A | Tras arrastrar un nodo | La etiqueta «Delega cuando…» se queda en la posición anterior, encima de `ui-designer` | Ocultar o recolocar la etiqueta al empezar el arrastre |
| m2 | A | Propuesta y aplicar | `context7` y `engram` quedan cortados por el borde izquierdo y sus nombres no se leen | Incluir todos los nodos visibles en el encuadre automático, o atenuarlos sin sacarlos del marco |
| m3 | A | Tras aplicar | Donde estaba «Mismo evento» queda un hueco entre `fmt-on-save` y `prettier` | Recolocar los hijos del grupo al desaparecer la etiqueta |
| m4 | A | Inicio, «Skills · 2» | Lleva un icono de capas cuyo significado («La política gana en pytest-skill») solo está en `title` y en el texto oculto | Quitarlo de entrada (no es una excepción que exija actuar) o añadirle una palabra visible |
| m5 | A | Inicio, lienzo | El grafo ocupa la franja de 125 a 490 px y deja vacía la mitad inferior | Centrar el encuadre inicial en vertical entre la barra superior y la del asistente |
| m6 | A | 1024 × 768, aplicar | En la diferencia de `reviewer.md`, la línea añadida se corta a la derecha («para eso está pr~») | Ajustar las líneas largas en el panel estrecho |
| m7 | B | Revisar | La miniatura del subgrafo es ilegible y no responde (un `div` sin rol ni foco). Funciona como adorno (S24) | Hacerla un enlace a la vista completa con su nombre accesible, o quitarla |
| m8 | B | Aplicado | El aviso «Listo. Respaldo guardado…» tapa «Volver a la conversación» | Llevar el aviso abajo o desplazar la cabecera |
| m9 | B | Estructura, tras arrastrar | La etiqueta de arista queda por debajo de `ui-designer` («Del… cuando») | Dibujar las etiquetas por encima de los nodos |
| m10 | C | Altura 2 del perfil | «Skills · 2» tiene tres hijos visibles (dos más la propuesta). Además, «sonnet» aparece como nodo hermano de `engram` aunque es un valor, no una pieza | Contar lo que se ve («Skills · 2 + 1 propuesta») y mostrar el modelo anulado dentro del agente principal |
| m11 | B y C | Capturas entregadas | Las capturas de B y C enseñan un solo estado, frente a los cuatro de la de A. La de B a 1024 muestra la conversación cortada en «Propone 3 cambios», un estado que no se reprodujo en el recorrido | Entregar las mismas cuatro vistas (inicio, inspección, propuesta y aplicar) en las tres maquetas |

Sobre la lista de `ui-slop-guard`, en lo observado solo aparecen el antetítulo de M6 (S06)
y la miniatura decorativa de m7 (S24). No se vieron degradados, desenfoque decorativo,
emojis, flechas en los botones ni rejillas de tarjetas idénticas. Ninguna paleta cae en el
recambio crema con terracota o negro con verde ácido. La menta de B se reserva para lo
nuevo, como dice su especificación.

## Comparativa y recomendación

| | A · Lienzo | B · Conversación | C · Capas |
|---|---|---|---|
| Entrada en 5 s | Clara, con el grafo como protagonista | La más limpia, sin grafo | Se entiende qué es, no qué hacer |
| Saturación en el flujo | Baja, con un punto denso en la propuesta | Baja, salvo el código de Revisar | Media o alta en la altura 2 y en el carril |
| Grafo interactivo | Completo y siempre presente | Solo en Estructura | Completo, a un clic |
| Asistente central | Flotante, propone sobre el lienzo | Es el centro | Carril lateral |
| Corporativo frente a personal | A demanda («Capas») | Por pregunta | Es la estructura misma |
| Hallazgos | 0 graves · 2 medios · 6 menores | 1 grave · 1 medio · 3 menores (más m11, compartido con C) | 1 grave · 5 medios · 1 menor (más m11, compartido con B) |

**Recomendación: A.** Es la que más se acerca a lo que pidió el usuario: un entorno limpio
cuyo centro es un grafo que se mueve e inspecciona, con el asistente encima que investiga,
propone, analiza seguridad y conflictos y dibuja el resultado en la misma estructura. Sus
hallazgos son de pulido (M1 y M2) y no de concepto. B es la mejor experiencia de asistente
y podría prestar a A su paso de «Revisar» con una sola pregunta y su progreso que coloca
piezas. C ordena mejor lo corporativo frente a lo personal, pero recupera densidad y
procedencia por elemento en el momento clave. Lo que A sacrifica es el arranque guiado por
conversación de B: quien no sabe qué pedir empieza mirando un lienzo.
