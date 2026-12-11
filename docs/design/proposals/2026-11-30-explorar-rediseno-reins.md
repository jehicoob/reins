# Tres caminos · Rediseño de Reins

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

<!-- Hermano en texto del tablero HTML. Mismo contenido que #data; sin inventar nada nuevo. -->

- **Fecha:** 2026-11-30
- **Tipo y función:** producto-app · operar · escritorio
- **Idea:** App de escritorio de código abierto para que un equipo configure sus harnesses
  de Claude Code y Codex (política, perfil, subagentes, MCP, skills) y trabaje con varias
  sesiones de esos harnesses a la vez.
- **Tablero:** `2026-11-30-explorar-rediseno-reins.html` · capturas `-1440.png` y `-390.png`
- **Especificación por camino para las maquetas:**
  [`2026-11-30-explorar-rediseno-reins-caminos.md`](2026-11-30-explorar-rediseno-reins-caminos.md)
- **Revisión independiente:** [`2026-11-30-explorar-rediseno-reins-revision.md`](2026-11-30-explorar-rediseno-reins-revision.md)
  (una ronda). Correcciones al final de este archivo.

## Lo que dijo el usuario

- «Para quién: mi equipo y otros usuarios; será de código abierto.»
- «Me gusta trabajar con varias sesiones a la vez, interactuar directamente con los
  harnesses propios de Claude o Codex, ver los subagentes, y una interfaz limpia y bien
  pensada.»
- «Sin reglas obligatorias ni prohibidas de estilo por ahora.» y «Sorpréndeme.»
- Sobre la interfaz actual: «poco intuitiva, no explica muchas cosas, no se entiende»; no
  muestra qué archivos genera Reins, dónde ni de dónde sale cada valor.
- El grafo de la vista de estructura (React Flow) no gustó nada: queda descartado.
- Quiere algo moderno, como una plataforma tipo Vercel o la consola de AWS, con Orca y herdr
  como ejemplo de trabajo con varias sesiones.

## Supuestos (sin confirmar)

- Tipo producto-app y no herramienta interna: lo usarán personas de fuera del equipo que
  eligen usarlo (código abierto).
- Solo escritorio (Tauri en macOS y Linux); la ventana estrecha se trata como adaptación, no
  como móvil.
- Títulos de sesión, archivos, subagentes, MCP, skills y líneas de config.toml de las
  muestras son ejemplos sacados de la especificación y del núcleo de Reins, no datos del
  usuario.
- Se rompe con el DESIGN.md actual (grafito y acero) porque el usuario pidió un rediseño
  completo; ningún camino conserva su identidad.
- Las tipografías propuestas no están instaladas en este equipo: el tablero las enseña con
  su alternativa del sistema, y el contenido de archivos y terminal sale en letra
  proporcional aunque el diseño lo pide en monoespaciada.
- Límites de la plantilla del tablero: la muestra de B omite el riel de sesiones y enseña
  solo la mesa (panel de chat, panel de terminal e inspector de subagentes) en columnas; los
  estados usan siempre un punto redondo, aunque el diseño pide una forma por estado; el
  texto «Buscar (campo con foco)» es un marcador fijo de la plantilla.
- En las muestras de A y C, el origen o la capa se ven como etiquetas en tinta (Política,
  Perfil, Ajeno) y no con colores de estado; los tintes de capa de C están en la
  especificación.

## Preguntas abiertas

- ¿Con qué pantalla debe abrirse Reins cada día: las sesiones (B) o el estado del harness (A
  y C)?
- ¿Entran ya en el rediseño los worktrees de git por sesión (decisión D7 aplazada)? Cambian
  cómo se agrupan las sesiones.
- ¿Tema claro, oscuro o ambos desde la primera versión? Los tres caminos necesitan su
  pareja, pero cuesta el doble de validación.

## Camino A · Consola de recursos

Reins como una consola tipo Vercel o AWS: cada pieza del harness es un recurso con su
página, su origen y sus archivos, y un panel de ayuda explica lo que se está viendo.

| Decisión | Valor |
|---|---|
| Paleta | `cool-white-slate` · bg #f7f9fa · surface #ecf0f2 · ink #1f3038 · muted #5d6b72 · accent #0d7480 / #ffffff · acento como texto: sí · como borde: sí |
| Estados | error #c02d2d · éxito #217342 · aviso #8c5a10 · info #2d64b6 |
| Tipografía | `geist` · Geist / Geist (neo-grotesk) · grotesca exacta y sobria, con Geist Mono para rutas y TOML; es la familia de la consola de Vercel, usada sin su negro ni su marca |
| Composición | workspace/bandeja · densidad media · barra superior con pestañas (la marca «Reins» lleva al Resumen) y selector de alcance; lista de recursos con su origen y, a la derecha, el panel «Info» del recurso seleccionado: qué es, de dónde sale, en qué archivos acaba y si el cliente lo cargó |
| Imagen | ninguna |
| Voz (institucional-claro) | Pantalla «Harness» · Vacío «Este perfil aún no declara subagentes, MCP ni skills. Añade el primero o importa tu configuración actual.» · Acción «Revisar cambios» · Error «No se aplicó: ~/.claude/settings.json cambió fuera de Reins desde la última aplicación. Revisa la diferencia antes de sobrescribirlo.» |
| Móvil | no aplica |
| Momento | Progreso honesto — Aplicar cambios: cada archivo pasa por respaldo, escritura y verificación con su paso real. Quieto: la lista de archivos con el texto del paso actual |
| Evita | El grafo de nodos, el panel lateral con once entradas planas y los «hereda» sin valor |
| Arriesga | Se parece a muchas consolas y puede quedar genérico; Sesiones es una pestaña más, así que trabajar con varias sesiones a la vez es menos fluido que en B |

## Camino B · Mesa de sesiones (recomendado)

Reins como un multiplexor tipo Orca o herdr: las sesiones de Claude Code y Codex ocupan
paneles en paralelo y la configuración del harness se abre como un panel más al lado del
trabajo.

| Decisión | Valor |
|---|---|
| Paleta | `green-black-bone` · bg #161c1a · surface #1f2725 · ink #e3e2da · muted #8e948d · accent #9fc7b8 / #161c1a · acento como texto: sí · como borde: sí |
| Estados | error #df7575 · éxito #39c671 · aviso #e69419 · info #6895d9 |
| Tipografía | `plex` · IBM Plex Sans / IBM Plex Sans (neo-grotesk) · la prosa del chat va en Plex Sans; terminal, rutas y filas de herramientas en Plex Mono |
| Composición | workspace/columnas · densidad alta · mesa de paneles: chat de «Validar login» con su petición de permiso, terminal de «Pasar a Vitest» e inspector con los subagentes en vivo de la sesión enfocada; el riel de sesiones (omitido en la muestra) y la configuración se abren como un panel más |
| Imagen | ninguna |
| Voz (directo-tecnico) | Pantalla «Sesiones en paralelo» · Vacío «No hay sesiones abiertas. Elige una carpeta y Claude Code o Codex; arranca con tu perfil activo.» · Acción «Nueva sesión» · Error «La terminal de «Changelog» se cerró porque codex terminó con un error. Mira las últimas líneas o reanuda la sesión.» |
| Móvil | no aplica |
| Momento | Atajo que se revela — al dividir un panel o cambiar de sesión con el ratón, aparece una vez el atajo junto al control. Quieto: el atajo siempre visible en el menú del panel |
| Evita | Separar Configurar y Trabajar en dos aplicaciones; la terminal como añadido secundario; los diálogos para permisos |
| Arriesga | Quien llega solo a configurar ve primero sesiones vacías; la densidad alta y el fondo oscuro cansan a personas no técnicas y exigen un tema claro equivalente; casi negro verdoso con Plex Mono roza el cliché «oscuro con verde y monoespaciada», que se evita con un acento salvia y la mono limitada a la terminal y las rutas |

**Qué conserva y qué cambia:** B parte de la vista Trabajar actual (`app/src/views/Work.tsx`)
y conserva estados de sesión, permisos en línea, árbol de subagentes y archivos tocados. Lo
nuevo son los paneles divisibles, la configuración como panel junto a la sesión, la franja
con el harness de cada sesión, el esquema por cliente en lugar del grafo, la paleta y la
tipografía (detalle en B.0 de la especificación).

## Camino C · Archivos con procedencia

Reins organizado por lo que realmente escribe: el navegador principal son los archivos de
Claude Code y Codex, y cada línea lleva en su margen la capa de la que sale (política,
perfil, Reins o ajeno), escrita.

| Decisión | Valor |
|---|---|
| Paleta | `stone-blueprint` · bg #dfdedb · surface #d3d2ce · ink #26251e · muted #5c5a53 · accent #2456d6 / #ffffff · acento como texto: sí · como borde: sí |
| Estados | error #9f2525 · éxito #1c5f36 · aviso #754b0d · info #265397 |
| Tipografía | `manrope` · Manrope / Manrope (geometric) · geométrica amable para el texto que explica; el contenido de los archivos va en JetBrains Mono |
| Composición | workspace/linea · densidad baja · navegación lateral con Archivos primero (es el inicio), Fuentes y Sesiones; el archivo abierto como una hoja de plano, con la marca y la etiqueta de capa de cada línea y la cadena del valor al pasar el foco |
| Imagen | ninguna |
| Voz (cercano-de-oficio) | Pantalla «config.toml de Codex» · Vacío «Reins aún no escribe en este archivo. Activa un perfil para ver qué líneas generará.» · Acción «Revisar y aplicar» · Error «config.toml tiene cambios a mano y Reins no lo pisa. Compara y elige qué versión se queda.» |
| Móvil | no aplica |
| Momento | Vacío que enseña — Archivos de un perfil nuevo: muestra el primer archivo que se generaría con su margen de capas y desaparece al aplicar. Quieto: el vacío con su acción |
| Evita | Esconder los archivos detrás de formularios; el color de capa sin etiqueta; los nodos y flechas |
| Arriesga | Pone delante un concepto técnico (archivos y capas) y deja las sesiones en segundo plano; el azul plano del acento queda cerca del azul por defecto de los frameworks (S22) y solo se justifica por la idea de plano; la procedencia por línea necesita un cambio en el núcleo |

## Recomendación

**B · Mesa de sesiones.** B pone delante lo que el usuario dice hacer cada día: varias
sesiones a la vez, la terminal nativa del harness y los subagentes a la vista; la
configuración se abre como un panel más junto a la sesión, así que «de dónde sale este
valor» y los archivos generados se ven sin salir del trabajo. B conserva lo que ya funciona
de la vista Trabajar actual (estados de sesión, permisos en línea, árbol de subagentes,
archivos tocados) y rehace lo criticado: Configurar pasa a paneles junto a la sesión, con
paneles divisibles, una franja con el harness de cada sesión y un esquema por cliente en
lugar del grafo. Frente a A, el prudente (consola con ayuda contextual, la más fácil de
entender para quien llega nuevo), B sacrifica descubribilidad para quien solo quiere
configurar y obliga a cuidar mucho el primer uso y la densidad. C es la apuesta más atrevida
y la que mejor responde a «no muestra archivos», pero subordina las sesiones y necesita un
cambio en el núcleo. Mezcla razonable: B con el panel de ayuda «Info» y la columna «Origen»
de A.

## Comprobaciones del tablero

Panel leído a 1440 px y a 390 px con Chromium sin interfaz el 2026-11-30, tras las
correcciones; sin fallos en ninguno de los dos anchos. Alto de página: 3441 px (1440) y
8943 px (390). Capturas de página completa regeneradas con esos altos.

- Cumple · Tres caminos (3).
- Cumple · Exactamente una recomendación (1).
- Cumple · Slug válido: «rediseno-reins».
- Cumple · Fecha AAAA-MM-DD: «2026-11-30».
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
- Cumple · B: composición «workspace/columnas» conocida.
- Cumple · C: contraste ≥ 4,5:1 en texto y estados; ≥ 3:1 en bordes.
- Cumple · C: alternativas tipográficas de la tabla.
- Cumple · C: el acento no se confunde con un estado.
- Cumple · C: campos completos para operar.
- Cumple · C: sin señales de texto generado.
- Cumple · C: composición «workspace/linea» conocida.
- Cumple · A: muestra sin recortes ni solapes.
- Cumple · B: muestra sin recortes ni solapes.
- Cumple · C: muestra sin recortes ni solapes.
- Cumple · A–B: 3 diferencias visibles (composición, densidad, navegación) + voz, momento; color ΔE fondo 88, acento 37.
- Cumple · A–C: 5 diferencias visibles (contraste, tipografía, composición, densidad, navegación) + voz, momento; color ΔE fondo 10, acento 77.
- Cumple · B–C: 5 diferencias visibles (contraste, tipografía, composición, densidad, navegación) + voz, momento; color ΔE fondo 79, acento 95.

Observaciones de las capturas que el panel no mide: A y B se ven con la misma letra
(Helvetica Neue) porque ninguna tipografía está instalada; la muestra de C enseña la línea
y su capa, pero la etiqueta queda a la derecha porque la plantilla no dibuja celdas a la
izquierda (la especificación pide el margen tintado de 88 px).

## Cambios tras la revisión independiente

| Hallazgo | Qué se cambió |
|---|---|
| G1 · B se leía como kanban | La muestra pasa a mesa de paneles: columna «Validar login» (chat, petición `pnpm test`), columna «Pasar a Vitest» (terminal, `$ pnpm vitest`) e inspector «Subagentes» (`ui-designer`, `browser-tester`). Navegación `ninguna` y buscador oculto para que quepan; el riel omitido queda declarado en los supuestos. La plantilla no se ha tocado. |
| G2 · C sin margen y con banda sin datos | La paleta cambia a `stone-blueprint` (sin `fields`, así que la banda desaparece) y la muestra enseña tres líneas reales de `config.toml` (`model`, `[mcp_servers.context7]`, `trust_level`) con su marca en el margen y su capa escrita (Perfil, Política, Ajeno). La especificación define los tintes de capa derivados (C.5). |
| M1 · A y C casi iguales | Con el fondo piedra de C, ΔE de fondo pasa de 2 a 10 y el contraste cambia de banda; además, las composiciones son distintas (bandeja frente a línea). |
| M2 · A sin «Info» ni «Origen» | La pestaña activa es Harness (la marca lleva al Resumen; A.1 se actualizó); las filas llevan «Origen: Política/Perfil» o «Anulado por la política», y el detalle de la derecha es el panel «Info» del recurso seleccionado. |
| M3 · continuidad de B con Trabajar | Línea en la recomendación y en la ficha de B; tabla B.0 en la especificación. |
| M4 · orden de C | Sin numeración; el orden Archivos · Fuentes · Sesiones es el mismo en la muestra y en C.1. |
| M5 · mono en el chat de B | Prosa del chat en Plex Sans; Plex Mono solo para terminal, rutas, herramientas, órdenes y diferencias (ficha y B.5). |
| M6 · contenido de Trabajar | §1.2.1 de la especificación: conversación, herramientas, delegaciones, permiso, terminal y archivos tocados de cada sesión, marcados [ejemplo]. |
| M7 · contenido de archivos | §1.2.2: `config.toml` con capa por línea y un cambio pendiente, `settings.json` con deriva, `CLAUDE.md`/`AGENTS.md` con los marcadores reales de `core/src/native.rs` y `agents/reviewer.md`/`.toml`, marcados [ejemplo]. |
| M8 · definiciones | Tabla con las ocho definiciones en §1.4.4. |
| m1 · formas de estado | Anotado: la plantilla solo dibuja puntos redondos; las formas siguen en §1.3 para la maqueta. |
| m2 · estados de archivo | Tabla de estados de archivo en §1.3 (deriva en aviso); el error de C ya no se colorea como deriva roja. |
| m3 · cifras de A | A.2.1 dice «3 subagentes · 2 MCP · 2 skills · sin hooks»; §1.2 declara que no hay hooks. |
| m4 · cliché en B | Nombrado en «Arriesga» (ficha y B.8). |
| m5 · Nueva sesión | Se abre como panel de la mesa, no como diálogo (B.2.1). |
| m6 · inicio con sesiones | Disposición inicial a 1440 px y resumen del harness en la cabecera del grupo Harness (B.1 y B.2.1). |
| m7 · secciones sin sitio | B.1 y C.1 colocan Variables, Adopción, Inventario y Ajustes; B.1 describe el riel plegado sin iconos. |
| m8 · marcador del buscador | Anotado como texto fijo de la plantilla; B lo oculta. |

## Elección

¿Cuál te representa mejor: A, B o C? También puedes mezclar (por ejemplo, «B con el panel de
ayuda de A» o «A con los archivos anotados de C»).

<!-- Tras la respuesta: la elección con las palabras del usuario, la dirección confirmada en
     una frase y lo que pasa a shape. -->
