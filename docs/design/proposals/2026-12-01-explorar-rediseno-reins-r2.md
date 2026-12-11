# Tres caminos · Rediseño de Reins (ronda 2)

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

<!-- Hermano en texto del tablero HTML. Mismo contenido que #data; sin inventar nada nuevo. -->

- **Fecha:** 2026-12-01
- **Tipo y función:** producto-app · operar · escritorio
- **Idea:** entorno de configuración de escritorio, de código abierto, para que una persona o
  un equipo vea, entienda y cambie con un asistente sus harnesses de Claude Code y Codex
  (política corporativa + perfil personal), sin que skills, hooks, plugins e instrucciones
  se pisen.
- **Tablero:** `2026-12-01-explorar-rediseno-reins-r2.html` · capturas `-1440.png` y `-390.png`
- **Especificación por camino para las maquetas navegables:**
  [`2026-12-01-explorar-rediseno-reins-r2-caminos.md`](2026-12-01-explorar-rediseno-reins-r2-caminos.md)
- **Ronda anterior (rechazada por saturada):** `2026-11-30-explorar-rediseno-reins*.md`
- **Revisión independiente:** pendiente (la encarga el principal).

## Lo que dijo el usuario

- «Mi centro de configuración, visual de archivos, asistente para aplicar cambios (que pueda
  investigar, proponer, analizar la seguridad, etc., customizable en reglas también).»
- «Tener la visual gráfica de la estructura (se me viene a la mente LangGraph),
  trazabilidad, usabilidad.»
- «Los cambios los haré mayoritariamente con el asistente.»
- «Modificación de skills, porque necesito que no se vayan a romper o interferir con otras,
  al igual que los hooks, plugins, AGENTS.md, etc.»
- «Enfoque en la visual: poder interactuar, mover cosas, inspeccionar, algo moderno con
  animaciones y transiciones.»
- «Necesito algo más limpio y visual.» Sobre la ronda anterior: «no me gustó ninguno, siento
  todo muy saturado de información».
- «Sin Trabajar: perfeccionar el enfoque a entorno de configuración personal y
  corporativo.» Público: su equipo y otros usuarios (código abierto). «Sorpréndeme»; sin
  reglas de estilo obligatorias.

## Supuestos (sin confirmar)

- producto-app · operar · solo escritorio (Tauri en macOS y Linux); sin capa Trabajar ni
  sesiones.
- Carga visual medida por pantalla: una pregunta, una acción primaria, un foco y como mucho
  siete grupos; procedencia, rutas y estados secundarios solo a demanda.
- El grafo se dibuja a medida (SVG y CSS, sin librería) y no copia el aspecto de React Flow
  rechazado.
- La plantilla del tablero no dibuja grafos: cada muestra enseña la vista de su camino más
  cercana a una lista (A: nodos con el inspector abierto; B: pasos del asistente; C: lo que
  necesita atención en una capa; los estados «al día» no se marcan). El grafo y el
  movimiento están en -caminos.md.
- Todos los nombres de las muestras son [ejemplo] tomados de docs/spec y de la ronda
  anterior: Política del equipo v1.2.0, perfil Personal, reviewer, pr-security-check,
  fmt-on-save, el hook ajeno de prettier y api.osv.dev.
- Detectar conflictos entre skills, hooks e instrucciones y las reglas del asistente no
  existen hoy en el núcleo: hay que especificarlas en docs/spec antes de construirlas.
- Las tipografías no están instaladas: el tablero las enseña con su alternativa del sistema.
  El tema elegido necesitará su pareja (claro u oscuro).

## Preguntas abiertas

- ¿Con qué debe abrirse Reins cada día: el lienzo (A), una petición al asistente (B) o las
  capas (C)?
- ¿Las posiciones de los nodos que mueves se guardan por perfil, o el grafo vuelve siempre a
  su orden automático?
- ¿Puede la política corporativa fijar reglas del asistente que la persona no puede quitar?
  Cambia la pantalla de reglas y el modelo de capas.

## Camino A · Lienzo (recomendado)

El harness es un lienzo de nodos que mueves e inspeccionas; el asistente flota encima como
una barra y dibuja sus propuestas sobre el mismo lienzo.

| Decisión | Valor |
|---|---|
| Paleta | `lunar-grey-bronze` · bg #111111 · surface #1c1c1c · ink #f2f2f2 · muted #8f8f8f · accent #a08672 / #111111 · acento como texto: sí · como borde: sí |
| Estados | error #dc6868 · éxito #39c671 · aviso #e69419 · info #5c8dd6 |
| Tipografía | `mona` · Mona Sans / Mona Sans (neo-grotesk) · grotesca firme y algo ancha con eje de anchura: los nombres de los nodos se leen a 12–14 px sobre fondo oscuro y se estrechan sin cambiar de familia; Geist Mono solo para rutas y contenido de archivos |
| Composición | workspace/bandeja · densidad baja · lienzo a pantalla completa con el grafo; arriba solo el perfil y el filtro de cliente, abajo la barra del asistente, y el inspector entra por la derecha al pulsar un nodo (la muestra enseña ese momento) |
| Imagen | ninguna: el propio grafo del harness es la imagen |
| Voz (directo-tecnico) | Pantalla «Estructura del harness» · Vacío «Aún no hay piezas. Adopta tu configuración actual o pide al asistente el primer subagente.» · Acción «Aplicar 3 cambios» · Error «No se aplicó: ~/.claude/settings.json cambió fuera de Reins. Compara antes de sobrescribirlo.» |
| Móvil | no aplica |
| Momento | Fila que confirma — el nodo afectado al aplicar: su borde pasa de discontinuo (propuesta) a continuo con un relevo breve del color de éxito. Quieto: el nodo con su estado final |
| Evita | Paneles de ayuda fijos, columnas de origen y recuentos a la vista; el aspecto de React Flow (tarjetas grises con asas y controles por defecto) |
| Arriesga | Un lienzo vacío o con muchas skills desorienta: hay que plegar las skills en un nodo y guiar el primer uso. El fondo oscuro exige un tema claro equivalente, y mover nodos añade estado de interfaz que hay que guardar |

## Camino B · Conversación que dibuja

Empiezas hablando: el asistente investiga, propone y comprueba seguridad y conflictos, y la
estructura aparece a su lado solo cuando hay algo que enseñar.

| Decisión | Valor |
|---|---|
| Paleta | `white-mint-tiles` · bg #ffffff · surface #f3f3f3 · ink #232323 · muted #6e6e6e · accent #a1ffcb / #232323 · acento como texto: no · como borde: no, se usa ink |
| Estados | error #c42e2e · éxito #227543 · aviso #915d10 · info #2e66ba |
| Tipografía | `outfit` · Outfit / Outfit (geometric) · geométrica limpia y cercana para una pantalla que es sobre todo conversación; DM Mono solo para rutas, órdenes y diferencias |
| Composición | workspace/linea · densidad media · inicio con una sola caja de petición centrada; al enviar, la conversación pasa a una columna izquierda con los pasos del asistente y a la derecha aparece solo la parte del grafo afectada, con lo nuevo relleno de menta (la muestra enseña los pasos) |
| Imagen | ninguna: la parte del grafo que toca la propuesta aparece junto a la conversación |
| Voz (cercano-de-oficio) | Pantalla «Asistente · perfil Personal» · Vacío «Cuéntale qué quieres cambiar. Antes de proponer nada revisará tus skills, hooks e instrucciones.» · Acción «Revisar la propuesta» · Error «El asistente no respondió en 120 s. Tu harness no ha cambiado: reinténtalo o acorta la petición.» |
| Móvil | no aplica |
| Momento | Progreso honesto — los pasos del asistente (leer, proponer, seguridad, conflictos): cada uno dice qué está leyendo realmente y el tiempo transcurrido. Quieto: el texto del paso actual |
| Evita | Abrir con un tablero de estado; enseñar el grafo entero cuando la tarea toca tres piezas; el chat como panel secundario |
| Arriesga | Quien quiere mirar antes de pedir tiene que ir a Estructura. Depende del tiempo de respuesta del agente (hasta 120 s). La menta solo rellena: nunca es texto ni foco, que van en tinta |

La franja menta bajo la muestra de B es la franja de paleta que dibuja la plantilla: en el
camino representa el relleno de lo que propone el asistente (nodos y líneas añadidas).

## Camino C · Capas

Reins como un espacio en tres alturas, capas, piezas y archivo, que recorres acercándote y
alejándote; el asistente acompaña en un carril que sabe dónde estás.

| Decisión | Valor |
|---|---|
| Paleta | `swap-pastels` · bg #c3d7e5 · surface #d0e0eb · ink #141414 · muted #4a5068 · accent #0f5257 / #ffffff · acento como texto: sí · como borde: sí · campos: salvia #cfd3cb (Política) y arena #e6dccd (Perfil), siempre con su nombre |
| Estados | error #a12626 · éxito #1c6138 · aviso #754b0d · info #265499 |
| Tipografía | `instrument` · Instrument Sans / Instrument Sans (neo-grotesk) · grotesca precisa y amable, pensada para software de diseño y productividad; su eje de anchura estrecha las rutas largas del nivel archivo. DM Mono para el contenido |
| Composición | workspace/tabla · densidad media · inicio con las capas en fila (Política + Perfil → Configuración efectiva → Claude Code y Codex), cada una en su campo de color con su nombre; al pulsar una capa la vista se acerca a sus piezas, y al pulsar una pieza, a su archivo (la muestra enseña lo que necesita atención en el perfil) |
| Imagen | ninguna: las capas en fila son la imagen de inicio |
| Voz (institucional-claro) | Pantalla «Perfil Personal · piezas» · Vacío «Sin política del equipo: todo sale de tu perfil. Importa un .reins si tu organización tiene una.» · Acción «Revisar y aplicar» · Error «La versión 1.1.0 es anterior a la activa (1.2.0). Impórtala solo si quieres volver atrás.» |
| Móvil | no aplica |
| Momento | Vacío que enseña — la capa Política cuando no hay política importada: enseña el primer paso y desaparece al importar. Quieto: el vacío con su acción |
| Evita | Mezclar política y perfil en la misma lista; esconder qué capa gana; campos de color sin su nombre |
| Arriesga | El zoom entre niveles marea si se abusa y es el camino más caro de construir. Un fondo pastel es inusual en una herramienta técnica, y los campos de color solo funcionan si siempre llevan su nombre |

## Recomendación

**A · Lienzo.** A es el que mejor responde a «mi centro de configuración» con «la visual
gráfica de la estructura»: abre en el grafo, que se mueve y se inspecciona, y el asistente
está a una tecla en una barra flotante que dibuja sus propuestas, la seguridad y los
conflictos sobre ese mismo lienzo, así que no hay que cambiar de vista para entender un
cambio. Frente a B, que es el más limpio y el que mejor sirve a «los cambios los haré con el
asistente», A sacrifica algo de calma en la primera vista a cambio de enseñar la estructura
sin pedirla. Frente a C, el atrevido (zoom espacial entre capas, piezas y archivo, el más
claro para separar política y perfil), A es más barato de construir y marea menos. Exige
agrupar bien (las skills se pliegan en un nodo), un primer uso para un lienzo vacío y un
tema claro equivalente. Mezcla razonable: A con la pantalla de inicio por petición de B, o A
con la vista de capas de C para la política.

## Comprobaciones del tablero

Panel leído con Chromium sin interfaz (chrome-headless-shell 1248) el 2026-12-01, a 1440 y a
390 px: sin fallos en ninguno de los dos anchos. Alto de página: 3315 px (1440) y 9144 px
(390). Capturas de página completa hechas con esos altos; el perfil temporal se borró.

- Cumple · Tres caminos (3).
- Cumple · Exactamente una recomendación (1).
- Cumple · Slug válido: «rediseno-reins-r2».
- Cumple · Fecha AAAA-MM-DD: «2026-12-01».
- Cumple · A: contraste ≥ 4,5:1 en texto y estados; ≥ 3:1 en bordes.
- Cumple · A: alternativas tipográficas de la tabla.
- Cumple · A: el acento no se confunde con un estado.
- Cumple · A: campos completos para operar.
- Cumple · A: sin señales de texto generado.
- Cumple · A: composición «workspace/bandeja» conocida.
- Cumple · B: contraste ≥ 4,5:1 en texto y estados; ≥ 3:1 en bordes.
- Cumple · B: alternativas tipográficas de la tabla.
- Cumple · B: el acento no se confunde con un estado.
- Cumple · B: campos completos para operar.
- Cumple · B: sin señales de texto generado.
- Cumple · B: composición «workspace/linea» conocida.
- Cumple · C: contraste ≥ 4,5:1 en texto y estados; ≥ 3:1 en bordes.
- Cumple · C: alternativas tipográficas de la tabla.
- Cumple · C: el acento no se confunde con un estado.
- Cumple · C: campos completos para operar.
- Cumple · C: sin señales de texto generado.
- Cumple · C: composición «workspace/tabla» conocida.
- Cumple · A: muestra sin recortes ni solapes.
- Cumple · B: muestra sin recortes ni solapes.
- Cumple · C: muestra sin recortes ni solapes.
- Cumple · A–B: 4 diferencias visibles (tipografía, composición, densidad, navegación) + voz, momento; color ΔE fondo 95, acento 58.
- Cumple · A–C: 4 diferencias visibles (temperatura, composición, densidad, navegación) + voz, momento; color ΔE fondo 80, acento 43.
- Cumple · B–C: 4 diferencias visibles (temperatura, tipografía, composición, navegación) + voz, momento; color ΔE fondo 18, acento 70.

Observaciones de las capturas que el panel no mide:

- Las tres muestras se ven con la letra de su alternativa (Helvetica Neue en A y C, Avenir
  Next en B), porque ninguna tipografía está instalada.
- Las líneas de error y de vacío bajo cada muestra son partes fijas de la plantilla, no de
  la pantalla de entrada: en las maquetas, el error y el vacío son estados aparte (§1.7 de
  -caminos.md).
- En A, la plantilla coloca «Aplicar 3 cambios» dentro del detalle; en el camino, ese botón
  vive en la barra superior y solo aparece si hay cambios (A.1).
- En C, la franja de paleta repite el color del fondo (cielo) y apenas se distingue; los
  campos de capa que importan (salvia y arena) están en la especificación (C.1 y C.5).
- Ningún camino muestra la forma de los estados (triángulo, rombo): la plantilla dibuja
  punto, relleno o contorno; las formas están en §1.3.
- Una primera versión de la muestra de A cortaba una línea de detalle (el panel lo marcó);
  se acortó. «de verdad» (señal de texto generado) aparecía en el momento de B, que el
  panel no revisa; se cambió por «realmente».

## Elección

¿Cuál te representa mejor: A, B o C? También puedes mezclar (por ejemplo, «A con el inicio
por petición de B» o «A con las capas de C para la política»).

<!-- Tras la respuesta: la elección con las palabras del usuario, la dirección confirmada en
     una frase y lo que pasa a shape. -->

## Elección (2026-12-01)

Palabras del usuario: «me encantó la opción A, creería que esa es la decisión final».

Dirección confirmada: **camino A · Lienzo**, con las correcciones de la revisión independiente
(`2026-12-01-maquetas-r2-revision.md`) aplicadas en `2026-12-01-maqueta-rediseno-reins-r2-A.html`.

Decisiones del usuario sobre las preguntas abiertas y desviaciones («sí a todo»):

- Reins se abre en el Lienzo.
- Las posiciones de los nodos se guardan por perfil.
- La política corporativa puede fijar reglas del asistente que el perfil no puede quitar.
- Se aprueban: marcadores de los conflictos ya existentes desde la entrada, aristas en reposo
  más claras (#4a4a4a sobre el tema oscuro), encuadre inicial centrado y sin el icono de capas
  en Skills.
- Se omite la pantalla en Penpot: la maqueta HTML navegable es la referencia de implementación.
- Se retira la capa «Trabajar»: Reins es el entorno de configuración personal y corporativo.

Siguiente paso: `shape` (estructura, estados, componentes, tema claro y DESIGN.md nuevo) e
implementación completa.
