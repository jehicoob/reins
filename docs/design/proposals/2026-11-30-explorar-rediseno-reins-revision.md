# Revisión independiente · Tres caminos del rediseño de Reins

> Las capturas PNG de esta propuesta no se publican en el repositorio abierto; se conservan
> en el archivo privado del proyecto.

- **Fecha:** 2026-11-30.
- **Qué se revisa:** el tablero `2026-11-30-explorar-rediseno-reins.html` (incluido su
  `#data`), su resumen `.md`, la especificación por camino `-caminos.md` y las capturas
  `-1440.png` y `-390.png`.
- **Quién:** otra instancia de `ui-designer` que no hizo el tablero, aplicando la operación
  `critique` de `ui-design`, la lista `references/explore/review-checklist.md` y
  `ui-slop-guard`. Es una sola ronda: aquí hay hallazgos, no se rehace nada.
- **Contexto contrastado:** `README.md`, `docs/spec/02`, `04`, `07`, `09`, `14` y `15`
  (solo para comprobar datos citados), `app/src/views/Work.tsx` (estados y agrupación del
  riel), la propuesta anterior `2026-11-revision-interfaz.md` y su maqueta
  `capturas/m5-trabajar-1440.png`.
- **Límites:** no se ha renderizado nada nuevo. Se han mirado las dos capturas entregadas y
  ampliado recortes de las muestras. Las tipografías de los tres caminos solo se ven con su
  fuente alternativa, así que esta revisión no juzga la tipografía real.

## Resumen

| Severidad | Número | Antes de enseñar el tablero |
|---|---|---|
| Grave | 2 | Corregirlos (los corrige el diseñador original) |
| Media | 8 | Corregirlos o declararlos en el tablero como supuesto o riesgo |
| Menor | 8 | Pueden quedar anotados en el `.md` |

Lo que ve el usuario en la captura de 1440 son tres listas con etiquetas de estado: una
consola clara, una lista oscura y una bandeja clara. Las ideas que distinguen cada camino
(paneles de sesión en paralelo con subagentes, margen de procedencia por capas, panel
«Info») están en los textos y en `-caminos.md`, pero las muestras no las enseñan.

## Hallazgos graves

### G1 · B (recomendado): la muestra se lee como un kanban y no enseña nada de lo que lo justifica

- **Qué se ve:** tres columnas tituladas por estado («Te espera», «Trabajando», «Error»),
  cada una con cajas que solo contienen el título de la sesión. Es la forma de un tablero
  kanban. No aparecen paneles con chat o terminal en vivo, el inspector de subagentes, la
  franja «Harness de esta sesión» ni el panel de configuración junto a una sesión.
- **Dónde:** captura de 1440, muestra de B (recorte ampliado, zona central). Campos de
  `#data`: `paths[1].structure: "columnas"` y `paths[1].samples.rows` (cuatro filas con
  `name`, `state` y `label`, sin contenido de sesión). El propio `.md` lo reconoce en un
  supuesto: «la estructura “columnas” del camino B representa paneles de sesión en
  paralelo, no un tablero kanban». Ese supuesto confirma el problema; no lo resuelve.
- **Impacto:** es el camino recomendado y su argumento («varias sesiones a la vez, la
  terminal nativa del harness y los subagentes a la vista») no se ve en ninguna parte del
  tablero. El usuario elegiría a partir de un kanban oscuro. Además, «ver los subagentes»
  y «el harness nativo», dos de sus seis peticiones, no aparecen en ninguna muestra de los
  tres caminos.
- **Corrección propuesta:** sustituir la muestra de B por dos paneles contiguos de sesión,
  uno con chat y otro con terminal, cada uno con su cabecera y su estado, más una franja
  estrecha de inspector con dos subagentes; los textos salen de §1.2 de `-caminos.md`.

### G2 · C: la firma del camino (el margen de procedencia) no aparece, y la franja azul contradice su propio «Evita»

- **Qué se ve:** una bandeja con tres archivos y, al lado, un detalle con tres líneas de
  texto llano («model: opus, de la política», «reviewer: de tu perfil», «Ver la cadena del
  valor»). No hay contenido de archivo, números de línea ni celdas de capa con etiqueta.
  Debajo de la muestra hay una banda azul cielo de ancho completo con el texto «Franja de
  color de la paleta · Rediseño de Reins». No contiene datos, enseña un solo tinte (de los
  cuatro de capa) y no lleva el nombre de la capa.
- **Dónde:** captura de 1440, muestra de C y la banda bajo ella. `#data`:
  `paths[2].samples.detail`. El campo `avoids` de C dice: «el color de capa sin etiqueta».
- **Impacto:** C es la apuesta atrevida que pide «sorpréndeme» y el tablero la presenta
  como «la que mejor responde a “no muestra archivos”», pero en la muestra no hay ningún
  archivo. Sin el margen, C parece una variante de A con navegación lateral (ver M1). La
  banda es relleno visual sin datos (S24) y hace justo lo que el camino dice evitar.
- **Corrección propuesta:** mostrar unas 8 líneas reales de `~/.codex/config.toml` con el
  margen de 88 px de C.2.2 (celdas tintadas con «Política», «Perfil» y «Reins» escritos) y
  sustituir la banda por la leyenda de capas con sus cuatro etiquetas, o quitarla.

## Hallazgos medios

### M1 · A y C: el color percibido no los separa

- **Qué se ve:** los dos tienen un fondo casi blanco (ΔE 2 según el propio panel), filas
  con etiqueta de estado a la derecha y un detalle de texto gris. Mirando la captura de
  1440 sin leer las fichas, solo los diferencian el acento (teal o magenta) y la posición
  de la navegación.
- **Dónde:** captura de 1440, muestras de A y C. Línea del panel «A–C: … color ΔE fondo 2».
  Las «Observaciones de las capturas» del `.md` y C.8 ya lo admiten.
- **Corrección propuesta:** al corregir G2, dejar que el margen tintado y la densidad baja
  carguen la diferencia; si aun así se parecen, dar a C una superficie de lectura propia
  (página de archivo sobre `surface`) en lugar de otra lista de filas.

### M2 · A: tampoco se ve su firma (el panel «Info» y la columna «Origen»)

- **Qué se ve:** una lista con «· política» o «· perfil» en el texto de cada fila. No hay
  enlace «Info», panel de ayuda ni columna «Origen» separada. La pestaña activa es
  «Resumen», pero el contenido es «Recursos del harness», que en A.2.2 corresponde a la
  pestaña Harness.
- **Dónde:** captura de 1440, muestra de A. `#data`: `paths[0].samples.nav` y
  `paths[0].samples.rows`.
- **Impacto:** A es la respuesta más directa a «no explica, no se entiende» y la base de la
  mezcla recomendada («B con el panel de ayuda “Info” y la columna “Origen” de A»). El
  usuario no puede valorar esa mezcla sin ver la pieza.
- **Corrección propuesta:** marcar activa la pestaña «Harness», separar «Origen» en una
  columna y añadir a la derecha un panel de ayuda estrecho abierto desde un enlace «Info».

### M3 · B: la mesa repite casi entera la vista Trabajar actual y el tablero no lo dice

- **Qué se ve:** riel agrupado por estado con «Necesita tu respuesta» arriba, chat con
  pestaña de terminal, permisos en línea con las tres acciones e inspector con el árbol de
  subagentes y «Archivos que tocó». Todo eso ya existe en `app/src/views/Work.tsx` (estado
  `needs`, grupo «Necesitan tu respuesta») y en la maqueta anterior `m5-trabajar-1440.png`,
  también oscura. Lo que B añade de verdad son los paneles divisibles, la configuración
  como panel, la franja de harness por sesión, el esquema por cliente y la paleta.
- **Dónde:** `-caminos.md` B.1–B.3 frente a `Work.tsx` (líneas 22–24 y 149) y la captura
  `m5`. El `.md` del tablero no menciona esta continuidad.
- **Impacto:** el usuario rechazó «la actual». Si no se le explica, puede ver B como «lo
  mismo en verde». Bien contado, es un argumento a favor: conserva lo que funciona y
  rehace la parte criticada (Configurar).
- **Corrección propuesta:** añadir a la ficha o a la recomendación de B una línea que
  separe lo que conserva de Trabajar y lo que es nuevo.

### M4 · C: tres pasos numerados «porque el orden es real», pero la app abre en el paso 2 y la muestra los ordena de otra forma

- **Qué se ve:** según C.1, la navegación es «1 Fuentes → 2 Archivos → 3 Sesiones» y se
  justifica la excepción a S09. Según C.2.1, el inicio es «Archivos que escribe Reins»
  (paso 2). La muestra ordena «Archivos, Fuentes, Sesiones, Cambios», sin números.
- **Dónde:** `#data` `paths[2].samples.nav` frente a `paths[2].composition` y C.1/C.2.1.
- **Impacto:** si se abre en el paso 2, la numeración deja de describir un recorrido y
  parece un asistente. Las sesiones, que son el uso diario, quedan como «paso 3».
- **Corrección propuesta:** o se quita la numeración y se deja el orden causa → efecto
  solo como agrupación, o se abre en Fuentes; en los dos casos, la muestra debe seguir el
  orden de la especificación.

### M5 · B: monoespaciada en el chat, en contra de la regla común 1.6

- **Qué se ve:** B.5 asigna IBM Plex Mono al «chat técnico, terminal y rutas», y la ficha
  dice que «el chat, la terminal y las rutas comparten métrica». La regla común 1.6 limita
  la monoespaciada a rutas, identificadores, TOML/JSON, terminal y diferencias (S16).
- **Dónde:** `-caminos.md` B.5 «Tipografía» frente a §1.6. `#data`: `paths[1].type`.
- **Impacto:** los mensajes del chat son prosa en Markdown y pierden legibilidad en
  monoespaciada; quien construya la maqueta tendrá que elegir entre dos reglas.
- **Corrección propuesta:** prosa del chat en Plex Sans y Plex Mono solo para código,
  rutas, filas de herramientas y terminal.

### M6 · Especificación: faltan los contenidos de ejemplo de Trabajar

- **Qué falta:** §1.2 da títulos y estados de las sesiones, pero no los mensajes del chat,
  las filas de herramientas, las delegaciones (qué subagentes usa «Auditar dependencias»,
  con qué modelo y qué tarea), la orden de la petición de permiso, las líneas de terminal
  de «Pasar a Vitest» y «Changelog» ni los archivos tocados por cada sesión.
- **Impacto:** la pantalla 6 de §1.5 y el criterio propio 4 dependen de ese contenido.
  Quien haga la maqueta tendría que inventarlo, y así entraría texto genérico.
- **Corrección propuesta:** añadir a §1.2 una conversación de ejemplo por sesión, o remitir
  explícitamente a la que ya existe en `2026-11-revision-interfaz/maqueta-trabajar.html`,
  marcada como [ejemplo].

### M7 · Especificación: faltan los contenidos de los archivos generados

- **Qué falta:** la vista previa de A.2.3/A.2.4, el inspector «Archivos generados» de
  B.2.5, la diferencia de Cambios en los tres caminos y, sobre todo, el visor de C.2.2
  (rangos de línea por capa) necesitan el texto de `settings.json`, `config.toml`,
  `CLAUDE.md` y `agents/reviewer.md`. Ninguno está escrito.
- **Impacto:** C no se puede maquetar sin inventar TOML y sin decidir qué líneas son de
  cada capa; A y B, sin inventar las diferencias.
- **Corrección propuesta:** añadir a §1.2 el contenido de dos archivos de ejemplo
  (`~/.codex/config.toml` y `~/.claude/settings.json`), con la capa de cada bloque y la
  diferencia «antes/después» de un cambio sin aplicar.

### M8 · Especificación: las definiciones de una línea que exige 1.4.4 no están escritas

- **Qué falta:** §1.4.4 obliga a que «política, perfil, subagente, MCP, skill, hook,
  cuarentena, deriva» tengan una definición de una línea. Solo hay algunas sueltas (Origen
  en A.6, la leyenda en C.6, subagente en A.4).
- **Impacto:** la petición «no explica» es la principal queja del usuario, y precisamente
  su texto queda a criterio de quien construya la maqueta.
- **Corrección propuesta:** añadir en §1.4 una tabla con las ocho definiciones, común a los
  tres caminos.

## Hallazgos menores

- **m1 · B · vocabulario de estado y forma.** La muestra usa puntos de color iguales para
  todos los estados (`#data` `paths[1].status_style: "punto"`), mientras que §1.3 exige una
  forma distinta para cada estado de sesión (rombo, anillo, rectángulo, punto hueco,
  cuadrado). Corrección: dibujar en la muestra al menos el rombo, el anillo y el cuadrado.
- **m2 · C · «Editado a mano» en rojo.** En la muestra va como `state: "error"`, pero §1.3
  clasifica «Cambió fuera de Reins (deriva)» como `warning`. Además, «Al día», «Cambia al
  aplicar» y «Editado a mano» no están en el vocabulario común. Corrección: añadir los
  estados de archivo a §1.3 y dejar la deriva en aviso.
- **m3 · A · cifras que no cuadran con los datos de ejemplo.** A.2.1 dice «4 subagentes · 2
  MCP · 2 skills · 1 hook», pero §1.2 define tres subagentes y ningún hook. Corrección:
  «3 subagentes · 2 MCP · 2 skills», o añadir un hook a §1.2.
- **m4 · B · cliché de recambio.** Casi negro verdoso con acento verde claro y Plex Mono
  muy presente queda cerca de «casi negro con verde ácido + monoespaciada técnica». Está
  razonado (continuidad con la terminal, S25) y el acento es salvia, no ácido, así que se
  acepta; conviene nombrarlo en «Arriesga».
- **m5 · B · nueva sesión sin contenedor definido.** B.6 da los campos de «Nueva sesión»
  pero no dice si es un panel de la mesa, un popover o un diálogo (S23). Corrección:
  abrirla como panel de la mesa, coherente con «Evita: los diálogos».
- **m6 · B · inicio con sesiones abiertas.** B.2.1 cubre la mesa vacía, pero no dice dónde
  se ve el estado del harness cuando ya hay sesiones (pantalla 1 de §1.5). Tampoco fija qué
  dos sesiones ocupan los paneles a 1440 en la maqueta. Corrección: definir la disposición
  inicial («Validar login» enfocada a la izquierda y «Pasar a Vitest» a la derecha) y el
  sitio del resumen del harness (cabecera del grupo Harness del riel).
- **m7 · B y C · secciones sin sitio en la navegación.** §1.5 pide sitio para Variables,
  Adopción, Inventario y Ajustes. B.1 solo coloca Variables; C.1, Variables y Ajustes. Con
  el riel de B plegado a 56 px y sin juego de iconos (D4), sus entradas de Harness no
  tienen forma definida. Corrección: completar la lista en B.1 y C.1 y decir qué muestra
  el riel plegado en esas entradas.
- **m8 · Tablero · restos de plantilla.** «Buscar (campo con foco)» aparece como texto
  dentro del campo de búsqueda en las tres muestras, y el vacío y el error conviven en la
  misma muestra. Es una convención del tablero, aceptable, pero el texto del marcador
  debería ser real («Buscar sesiones, recursos o archivos»).

## Juicio sobre la adecuación al caso

**Cobertura de lo que pidió el usuario**, en especificación y en muestra:

| Petición | En la especificación (`-caminos.md`) | En las muestras del tablero |
|---|---|---|
| Varias sesiones en paralelo | Sí en los tres (rejilla en A, paneles en B, fijar 2 en C) | Solo listas o columnas de títulos; ningún panel en paralelo (G1) |
| Harness nativo (chat y terminal) | Sí en los tres, con los límites de Codex dichos | No aparece |
| Subagentes visibles | Sí (pestaña en A, inspector en B, línea de tiempo en C) | No aparece |
| De dónde sale cada valor | Sí y bien resuelto (§1.4, cadena con `resolveChain`) | Solo como texto («· política», «de la política») |
| Mostrar archivos | Sí (`Op.path`, `Op.preview`; C lo hace eje) | Solo nombres de archivo en C, sin contenido (G2) |
| Estructura sin grafos | Sí, tres soluciones distintas (árbol en tabla, esquema por cliente, plano por capas) | No aparece en ninguna muestra |
| Moderno tipo Vercel/AWS y Orca/herdr | A sigue a Vercel/AWS (Cloudscape); B, a Orca/herdr | Sí en paleta y navegación |

La especificación responde bien a las seis peticiones y a las quejas: el patrón común de
§1.4 es lo mejor de la propuesta. El tablero, en cambio, enseña tres listas con etiquetas
y deja fuera justo lo que el usuario dijo valorar. Son **tres direcciones reales en
estructura y concepto**, pero **en la captura se perciben como dos variantes claras y una
oscura** hasta que se corrijan G1, G2 y M2.

**Tipo y función:** `producto-app · operar · escritorio` es correcto para una app Tauri de
código abierto. La densidad alta de B en el camino recomendado es coherente con «operar»;
se acepta para usuarios técnicos, con el riesgo ya declarado para quienes no lo son.

**«Sorpréndeme»:** el planteamiento sorprendente es C (el archivo como eje y la procedencia
línea a línea). Visualmente, ningún camino arriesga más allá de una buena consola. Mientras
no se vea el margen de procedencia, el tablero no cumple esa petición de forma visible.

**Recomendación (B, con «Info» y «Origen» de A):** es adecuada. B pone delante el uso
diario que describió el usuario, admite lo que sacrifica (descubrimiento para quien solo
configura, densidad, tema claro pendiente) y la mezcla con A cubre la queja principal («no
explica»). Para que la elección sea informada faltan tres cosas: que la muestra de B
enseñe lo que se recomienda (G1), que se diga qué conserva B de la vista Trabajar actual
(M3) y que se vea la pieza de A que se propone mezclar (M2). El coste alto de `PaneLayout`
ya está en B.8.

**Preguntas abiertas:** las tres cambian el diseño (pantalla de inicio, worktrees D7, tema)
y no son detalles propios de `shape`. Bien elegidas.

**Datos del tablero:** los datos concretos comprobados salen de la especificación o están
marcados: Claude Code 2.1.332 y codex-cli 0.172.0 (`docs/spec/09` y `15`), límite de
50 MB (`07`), 240 s para «Probar» (`14`), respaldo en `~/.config/reins/backups`
(`02` y `04`). No hay cifras de uso, personas ni testimonios inventados. La única
incoherencia encontrada es m3. No se han visto señales de texto generado en tesis,
«Evita» ni «Arriesga».

**Forma:** las capturas son de página completa en los dos anchos (3133 px y 8406 px). En
los recortes revisados no hay textos cortados ni solapes; a 390 px las muestras se reducen
y el pie avisa de que se juzguen a 1440. Las tipografías solo se ven con su alternativa,
y A y B salen con la misma letra; está declarado como riesgo.

## ¿Basta `-caminos.md` para construir una maqueta navegable sin improvisar?

**Sí en estructura y no en contenido.** Navegación, pantallas, componentes, estados (carga,
vacío y error por pantalla), tokens, escala tipográfica, espaciado, radios, anchos de
ventana y criterios de aceptación están definidos con un nivel poco habitual y bastan para
la parte de configuración de A y B. Antes de encargar la maqueta del camino elegido hay que
añadir:

1. Las conversaciones, delegaciones, permisos, terminal y archivos tocados de ejemplo para
   Trabajar (M6).
2. El contenido de al menos dos archivos generados, con la capa por bloque y una diferencia
   (M7). Para C es imprescindible.
3. Las ocho definiciones de términos (M8).
4. La resolución de las contradicciones internas: monoespaciada en el chat (M5), orden y
   numeración de C (M4), estados de archivo (m2), cifras de A (m3), contenedor de «Nueva
   sesión» y disposición inicial de B (m5, m6) y entradas de navegación que faltan (m7).

Con esos añadidos, una maqueta de B o de A se puede construir sin preguntar. C, además,
depende del hueco del núcleo señalado en C.9: la maqueta puede mostrarlo, pero conviene
marcar en ella la procedencia por línea como «requiere núcleo».
