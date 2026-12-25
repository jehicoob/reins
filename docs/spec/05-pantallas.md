# 05 · Pantallas de la aplicación

> **Marco actual (sin publicar): «Lienzo».** Diseño aprobado en `DESIGN.md` (camino A,
> `docs/design/proposals/2026-12-01-explorar-rediseno-reins-r2.md`, sección «Elección»).
> El detalle del lienzo está en `16-lienzo.md`; los conflictos, en `17-conflictos.md`; las
> reglas del asistente, en `18-reglas-asistente.md`. La tabla de la versión 0.1 se conserva
> al final como histórico.

Reins abre siempre en el lienzo: la estructura del harness (agente principal,
instrucciones, subagentes, skills, hooks, MCP y plugins) dibujada como grafo, con solo
las excepciones marcadas. Todas las acciones usan el mismo núcleo que el CLI; la interfaz
nunca escribe configuración por su cuenta.

## Superficies

| Superficie | Cuándo aparece | Qué muestra | Acciones |
|---|---|---|---|
| **Barra superior** | Siempre | Perfil activo (o la política), filtro de cliente (Ambos, Claude Code, Codex), «Aplicar n cambios» y el menú «⋯» | Cambiar de perfil o de ámbito, filtrar, abrir el panel de aplicar, abrir hojas |
| **Lienzo** | Siempre (o la vista de lista) | Nodos y aristas; marcas de conflicto, «Gana la política», «Propuesta», «Cambió fuera», variable que falta | Seleccionar, arrastrar (se guarda por perfil), desplegar grupos, zoom, encajar, ordenar |
| **Vista de lista** | Tecla L o «Ver como lista» | La misma estructura como árbol accesible, con las relaciones en texto | Recorrer con flechas, inspeccionar, volver al lienzo |
| **Inspector** | Al seleccionar un nodo o un conflicto | Ficha de la pieza: descripción, valor por cliente, origen, conflictos y una acción primaria según la marca más grave | Pedir un cambio o resolver con el asistente, editar, ver archivo, «¿De dónde sale?», probar |
| **Asistente** | ⌘K o la barra inferior | Conversación por perfil, propuesta con cambios P1…Pn, análisis (seguridad, conflictos, archivos) y guardado con confirmación | Enviar, adjuntar imagen, leer la web, guardar, ajustar en el editor, descartar |
| **Aplicar** | «Aplicar n cambios» o tras guardar | Archivos que se van a escribir con su diff; los problemas que impiden aplicar | Aplicar con respaldo, las acciones de cada problema, ir a Historial |
| **Archivos** | «Ver archivo», «Ver en archivos» o el menú | Lo que Reins escribe en cada cliente o la vista previa de una propuesta | Recorrer archivos, mostrar en Finder |
| **Comparar con el disco** | «Comparar» en un problema | Lo que hay en el disco frente a lo que escribe Reins | Sustituir, usar la de Reins, conservar, dejar de gestionar o pedir ayuda |
| **Hojas** | Menú «⋯» o ⌘P | Perfiles, Editor, Biblioteca, Variables, Adopción, Historial, Reglas del asistente, Clientes y avisos, Ajustes | Las de cada vista |

**«Clientes y avisos»** reúne todos los problemas en «Impiden aplicar» y «Avisos», cada uno con su
acción principal y las demás en «⋯». La pieza y «Aplicar» muestran los mismos, con los mismos textos
(`24-resolucion-de-problemas.md`).

## Teclado

⌘K asistente · ⌘P «Ir a…» · ⌘, ajustes · ⌘+ / ⌘− / ⌘0 zoom y encajar · Esc cierra en
orden (menú, hoja, panel, selección) · dentro del lienzo o la lista: C capas, L lista,
O ordenar; flechas para ir a la pieza vecina, Intro para inspeccionar, Opción + flechas
para mover 8 px.

## Estados obligatorios

Cada superficie contempla carga, vacío (harness sin piezas: «Adoptar mi configuración
actual» o «Empezar con el asistente»), error y «sin clientes detectados». Una acción en
curso deshabilita sus botones y muestra su progreso real (segundos transcurridos); no hay
progreso simulado.

## Accesibilidad

Foco visible en todo control; nodos como botones con tabindex itinerante y etiqueta
completa (tipo, nombre, marcas); vista de lista equivalente (`role="tree"`); menús con
flechas y Esc devolviendo el foco; hojas como `<dialog>` modal con retorno del foco;
estados con texto además del color; movimiento reducido respeta
`prefers-reduced-motion`.

## Histórico: versión 0.1

| Pantalla | Qué muestra | Acciones |
|---|---|---|
| Resumen | Providers detectados, recuento de validación y estado de la última aplicación | Volver a detectar |
| Configuración | Configuración efectiva por tipo, con origen y anulaciones | — |
| Capa personal | Editor del `personal.toml` con validación | Validar, Guardar |
| Cambios | Plan por provider: operación, destino y motivo | Aplicar, Revertir |
| Inventario | Lo instalado en cada provider, con propietario | — |
