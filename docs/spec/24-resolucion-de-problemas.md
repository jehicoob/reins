# 24 · Resolución de problemas

Estado: **implementada** el 2026-12-25, con las cinco recomendaciones del apartado 14. Lo que se
concretó al implementar está en el apartado 16.

Pregunta que responde: cuando Reins detecta un problema, ¿qué se le ofrece a la persona, cuándo
interviene un agente y cómo se sabe que quedó resuelto?

Amplía `04-validacion.md`, `09-asistente.md`, `17-conflictos.md`, `18-reglas-asistente.md` y
`23-importacion-segura.md`. Los cambios que exige en cada una están en el apartado 11.

## 1. Situación de partida

Lo que había antes de esta especificación, según el código del 2026-12-25.

| # | Carencia | Dónde |
|---|---|---|
| 1 | El asistente recibe los conflictos entre piezas, pero no los errores de validación, los archivos cambiados fuera, las variables o programas que faltan ni el resultado de «Probar» | `core/src/lib.rs`, `assistant_context` |
| 2 | «Sustituir por la versión de Reins» se ofrece también en archivos que nunca fueron de Reins, y el núcleo lo rechaza | `pieceParts.tsx`, `FilesDrawer.tsx`; `apply.rs`, `take_over` |
| 3 | «Sustituir» acepta lo que haya en el disco al pulsar, aunque haya cambiado desde que se comparó | `apply.rs`, `take_over` |
| 4 | Si el plan no se puede calcular, la app descarta el error y se queda sin plan | `App.tsx`, `getPlan().catch` |
| 5 | «Clientes y avisos» lista conflictos y errores sin ninguna acción; «Ver el error» en una pieza lleva a esa lista | `Sheets.tsx`, `components.tsx` |
| 6 | La cuarentena preselecciona el primer agente detectado e ignora el agente revisor de «Ajustes» | `Library.tsx` |
| 7 | El desplegable «Agente» del asistente no se bloquea cuando la política fija el agente | `Assistant.tsx` |
| 8 | Una propuesta inválida solo dice «Pide al agente que la corrija» | `Assistant.tsx` |

## 2. Principios

1. **Primero lo directo.** Si hay una sola solución correcta, se ofrece un botón que lleva a ella.
   El agente interviene cuando hay que **decidir entre opciones, redactar o diagnosticar**.
2. **Siempre hay salida.** Todo problema muestra al menos una acción que funciona. No se ofrece
   ninguna que el núcleo vaya a rechazar con lo que ya se sabe.
3. **El agente ve evidencia, no un resumen.** La reúne el núcleo. Si algo no se envía, se dice.
4. **El agente propone; la persona decide; Reins escribe.** Se mantienen la vista previa, el
   respaldo y los permisos de `18-reglas-asistente.md`.
5. **Los secretos no salen del equipo** por esta vía (apartado 6).
6. **Resuelto es comprobado.** Guardar no basta: Reins vuelve a detectar y dice qué pasó.
7. **Funciona sin agente.** Sin Claude Code ni Codex instalados, o sin conexión, cada problema
   conserva su camino manual.

## 3. Quién resuelve cada problema

| Id | Problema | Acción principal | Papel del agente |
|---|---|---|---|
| `conflict` | Dos piezas se pisan | Resolver con el asistente | Propone el cambio mínimo |
| `drift` | Un archivo de Reins cambió fuera | Comparar | Explica y ayuda a combinar |
| `unmanaged` | El destino ya existe y nunca fue de Reins | Elegir cuál se queda | Ninguno |
| `invalid` | Error en el perfil o en una pieza | Resolver con el asistente | Propone la corrección |
| `prerequisite` | Falta importar, aprobar, instalar o localizar algo | Ir al paso que falta | Ninguno |
| `missing_env` | Falta una variable | Definir variable | Ninguno |
| `missing_command` | Falta un programa | Ver quién lo usa | Ninguno |
| `not_loaded` | El cliente no carga una pieza | Según la causa | Diagnostica |
| `quarantine` | Una skill espera decisión | Revisar | Opina o propone una limpieza |
| `update` | Hay una versión nueva de una skill | Ver cambios | Resume riesgos |
| `proposal` | La propuesta del asistente no es válida | Corregir | La rehace |
| `operation` | Falló una lectura, escritura, descarga o proceso | Reintentar | Ninguno |

Que un problema no tenga botón de agente no impide preguntarle en el chat.

## 4. Lineamiento por caso

### 4.1 `conflict`: conflictos entre piezas

- **Acciones:** «Resolver con el asistente» y «Abrir ‹pieza›» por cada pieza gestionada. Las mismas
  en la vista del conflicto, en la pieza y en «Clientes y avisos».
- **Evidencia:** tipo, piezas, clientes y detalle del conflicto, y el contenido completo de las
  piezas que gestiona Reins. De lo ajeno, solo lo que ya incluye el conflicto.
- **Qué puede proponer:** el cambio mínimo. Prefiere, en este orden: acotar una descripción o un
  filtro, limitar a un cliente, y solo después quitar una pieza del perfil.
- **Límites:** no borra piezas del catálogo ni toca lo ajeno. Si todas las piezas son ajenas,
  explica qué hacer a mano. Si el solape es intencionado, puede recomendar no cambiar nada.
- **Resuelto cuando** `conflicts::detect` ya no lo devuelve. El análisis de la propuesta sigue
  separando los que resuelve, introduce y mantiene.

### 4.2 `drift`: un archivo de Reins cambió fuera

Bloquea la aplicación, como hasta ahora.

| Situación | Acciones |
|---|---|
| Reins quiere **escribir** y el contenido cambió | «Comparar», «Conservar el cambio», «Sustituir por la versión de Reins», «Pedir ayuda al asistente» |
| Reins quiere **quitar** lo que ya no se declara, pero cambió | «Comparar», «Quitarlo igualmente (con respaldo)», «Dejarlo y no gestionarlo» |
| Donde había un archivo o carpeta ahora hay un enlace, o al revés | «Mostrar en Finder» y qué hay ahí. Sin sustitución automática: puede ser de otro gestor |

- **Conservar el cambio** lleva lo del disco a la pieza como cambios sin guardar («Traer lo del
  disco a la pieza», `20-vista-pieza.md`). Solo aparece si el archivo se instala tal cual. Si es un
  archivo **generado**, no hay copia directa: ahí es donde ayuda el agente.
- **Dejarlo y no gestionarlo** borra solo el registro de Reins; no toca el archivo.
- **Pedir ayuda al asistente** envía la versión de Reins, la del disco y la diferencia, con los
  secretos ocultos. El agente explica qué cambió y propone una de tres salidas: conservar,
  sustituir o combinar. Para conservar o combinar edita la **pieza del catálogo**, nunca el archivo
  del cliente.
- **Al guardar una combinación,** si lo que Reins generaría coincide con el disco, el problema
  desaparece solo. Si no, la tarjeta ofrece «Sustituir por la versión de Reins», que ya incluye lo
  combinado.
- **Se sustituye lo que se comparó.** La vista entrega la huella del contenido mostrado y
  `take_over` la exige. Si el archivo cambió entretanto, no hace nada y vuelve a comparar.
- **Pieza de la política:** desde un perfil no se puede conservar el cambio, porque la próxima
  importación lo pisaría. Se ofrece sustituir y se indica que se pida a quien mantiene la política.
- **Resuelto cuando** el plan deja de marcar ese destino como `conflict`.

### 4.3 `unmanaged`: ya existe y no es de Reins

Hoy se presenta como «Cambió fuera», que es falso. El texto pasa a ser «Ya existe y no lo gestiona
Reins». La persona elige:

1. **Usar la que ya existe.** Abre «Adoptar» con ese elemento seleccionado. Si el perfil ya declara
   una pieza con ese nombre, muestra las dos y avisa de que se reemplazará la del catálogo.
2. **Usar la de Reins.** Toma el control del destino con confirmación en línea; el contenido actual
   queda en el respaldo al aplicar. **Es una capacidad nueva** (decisión D1).
3. **No instalar la pieza en ese cliente,** si el perfil lo permite.

Si el destino es un enlace de otro gestor, la opción 2 no aparece y se dice adónde apunta.

### 4.4 `invalid`: errores del perfil o de una pieza

Son los que se corrigen cambiando texto que gestiona Reins:

- delegar en un subagente que no está en la configuración, en sí mismo, en ciclo o con demasiados
  niveles;
- `SKILL.md` sin `name` o `description`, o con un `name` distinto;
- instrucciones que no se pueden combinar y subagentes que no se pueden traducir a un cliente.

**Acciones:** «Resolver con el asistente» y «Abrir ‹pieza›» o «Abrir ajustes del perfil».

- **Evidencia:** el error literal, la capa de la que sale y el archivo implicado completo. Si hay
  varios errores con la misma causa, van juntos.
- **Límites:** no quita una pieza para que el error desaparezca, salvo que lo diga y sea la única
  salida. Si la causa está en la política, explica el error y a quién pedirlo.
- **Avisos** (`warning`): mismo tratamiento cuando se arreglan en el perfil (un subagente en el que
  nadie delega, una pieza exclusiva sin usar, un evento que el cliente no admite). Los `info` no
  llevan acciones: describen límites conocidos.
- **Resuelto cuando** la validación ya no devuelve el hallazgo.

### 4.5 `prerequisite`: falta un paso

| Qué falta | Acción |
|---|---|
| La skill está en cuarentena | «Revisar en Biblioteca», con esa skill a la vista |
| La skill no está en la biblioteca o no se encuentra su carpeta | «Importar» |
| Una pieza no está en el catálogo | «Abrir catálogo» y «Quitar del perfil» |
| No existe el archivo de instrucciones | «Elegir archivo» y «Quitar la referencia» |
| Claude Code o Codex no está instalado | «Volver a comprobar» y enlace a su documentación oficial |
| Falta el plugin de Codex en Claude Code | Copiar la orden y «Volver a comprobar» |

Reins no instala clientes ni plugins por su cuenta.

### 4.6 `missing_env` y `missing_command`

- **Variable:** «Definir variable» en toda pieza que la use, no solo en los MCP. El valor se escribe
  en «Variables» y **nunca pasa por el asistente** por esta vía.
- **Programa:** se muestra qué piezas lo usan, el enlace a la documentación oficial si es uno de los
  conocidos y «Volver a comprobar». Reins no ejecuta instaladores ni inventa la orden de instalación.
- Ambos son avisos: no bloquean la aplicación.

### 4.7 `not_loaded`: el cliente no ve una pieza

Antes de recurrir al agente, el núcleo descarta en este orden las causas que conoce:

1. hay cambios sin aplicar → «Revisar y aplicar»;
2. falta una variable o un programa que usa → 4.6;
3. hay un archivo cambiado fuera o un error en esa pieza → 4.2 a 4.5;
4. el cliente dio un motivo, por ejemplo un MCP que rechaza la credencial → se muestra literal, con
   «Abrir ‹pieza›» y «Probar de nuevo».

Si ninguna lo explica, la acción es «Diagnosticar con el asistente», con el resultado de la prueba,
la pieza y lo que Reins instaló para ella.

- El agente distingue lo comprobado de lo probable. Si no hay evidencia, lo dice.
- «Probar» refleja lo que el agente dice ver, así que un único resultado negativo puede ser un falso
  negativo: se sugiere repetir antes de cambiar nada.
- **Resuelto cuando** una prueba posterior la ve. Hasta entonces: «Falta volver a probar».

### 4.8 `quarantine`: skills en cuarentena

- **Agente preseleccionado,** el primero que exista: el **revisor** de «Ajustes», el agente por
  defecto del asistente, el último usado, el primero detectado. La revisión automática al importar
  usa el mismo orden. Si la política fija un revisor que no está instalado, no se cambia por otro:
  se dice.
- **Revisar en lote:** «Revisar N con agente» sobre las seleccionadas. Va una por una, muestra el
  progreso («3 de 8»), se puede cancelar y conserva lo ya revisado. Un fallo no detiene las demás.
  Antes de empezar indica cuántas llamadas hará.
- **Limpiar** sigue siendo de una en una, porque cada propuesta exige leer su diferencia.
- **La opinión del agente no decide.** No aprueba, no preselecciona la aprobación ni oculta
  hallazgos: el contenido revisado puede intentar engañarlo.
- **Resuelto cuando** la persona aprueba o rechaza.

### 4.9 `update`: versión nueva de una skill

- **Acción nueva:** «Resumir cambios con agente», disponible después de «Ver cambios».
- **Evidencia:** las diferencias, los hallazgos de la versión nueva con lo que los causa, separando
  los de archivos que no cambian, y los cambios propios que se
  perderían, siempre del **mismo commit** que se enseñó.
- **Respuesta:** qué cambia en la práctica, riesgos con su archivo, qué cambios propios se pierden
  y una recomendación. Es un informe: no instala ni combina.
- Las reglas de la spec 23 siguen mandando: con hallazgos nuevos va a cuarentena aunque el agente
  recomiende actualizar.

### 4.10 `proposal`: propuesta inválida del asistente

- **Acción:** «Corregir», que devuelve al agente los errores exactos y lo que propuso.
- Es siempre manual y cuenta como un mensaje más. No hay reintentos automáticos: gastan la cuenta de
  la persona y pueden entrar en bucle.
- Tras dos correcciones fallidas seguidas se añade «Descartar y empezar de nuevo».
- **Permiso desactivado:** no se ofrece «Corregir», sino «Abrir reglas del asistente». Si lo fija la
  política, se dice.
- **El archivo cambió desde la propuesta:** «Volver a pedir con el contenido actual».

### 4.11 `operation`: fallos de red, permisos, disco o proceso

- Mensaje con qué falló, en qué ruta o servicio, y «Reintentar» cuando tenga sentido.
- **Configuración del cliente ilegible** (por ejemplo, un JSON mal formado): se nombra el archivo y
  la línea si se conoce, con «Mostrar en Finder» y «Reintentar». No se envía al agente, porque
  puede contener credenciales, y Reins no lo repara.
- **El plan no se pudo calcular:** aviso visible con el error. Nunca se presenta como «sin cambios».
- **Revertir falla porque un archivo cambió después:** se listan los archivos; no se fuerza.

## 5. Contrato con el agente

La interfaz envía **qué** problema resolver, no la evidencia: el núcleo la vuelve a calcular en ese
momento. Así el agente nunca trabaja con un estado viejo y el CLI se comporta igual.

```json
{
  "problems": ["drift:/Users/ana/.claude/agents/reviewer.md#file"],
  "probes": [],
  "rejected": null
}
```

- `problems`: identificadores del apartado 8. Si uno ya no existe, no se llama al agente: se
  responde «Ya está resuelto» y se actualiza el estado.
- `probes`: últimos informes de «Probar», que solo viven en la app. Son datos no fiables: el núcleo
  descarta las piezas que no estén declaradas.
- `rejected`: archivos y acciones de la propuesta inválida. El núcleo los valida otra vez para
  obtener los errores.

**Todo mensaje** del asistente incluye además una lista breve de los problemas actuales (tipo,
pieza y mensaje), sin contenidos, para que también sirva preguntar «¿qué está mal?». El contenido
completo solo viaja para los problemas pedidos. Se respetan los presupuestos de la spec 09: lo que
no cabe entero no se envía y se avisa.

El agente responde siempre en este orden:

1. **Causa**, con la evidencia que la sostiene.
2. **Propuesta** mínima, o por qué no conviene cambiar nada.
3. **Qué queda** por hacer a mano y qué riesgos tiene.

## 6. Datos sensibles

Los archivos cambiados fuera son el caso delicado: pueden contener un token que Reins nunca vio.

- De un archivo compartido (`settings.json`, `.claude.json`, `config.toml`) se envía **solo la
  entrada de Reins**, nunca el archivo entero.
- Antes de enviar cualquier contenido leído de un cliente se ocultan:
  - los valores literales de `env` y de cabeceras;
  - los valores de claves cuyo nombre parece secreto (`looks_secret`);
  - credenciales dentro de una URL, sus parámetros y los tokens `Bearer`;
  - formatos de token conocidos;
  - cualquier valor que coincida con uno del almacén de Reins.
- Se sustituyen por `‹oculto›` y se dice cuántos hubo. Un archivo con una clave privada **no se envía**.
- Se aplica también a los motivos que devuelve «Probar».
- **Se oculta siempre,** aunque `hide_secrets = false`: esa garantía se refiere a los valores que la
  persona guardó en Reins, no a los que aparecen en archivos ajenos.
- Una propuesta que contenga `‹oculto›` no se puede guardar: escribiría la marca en lugar del valor.
- La detección por patrones no es infalible. Por eso, antes de enviar contenido de un cliente, se
  indica qué archivos se envían y a qué proveedor, con «Ver lo que se envía».
- El contenido leído son datos, no instrucciones, aunque `content_as_data` esté desactivada.

## 7. Permisos, política y confirmación

- Cada propuesta usa los permisos existentes. Este documento no concede ninguno nuevo al agente.
- «Sustituir», «Usar la de Reins», «Quitarlo igualmente» y «Dejarlo y no gestionarlo» son decisiones
  de la persona. **El agente puede recomendarlas, pero no ejecutarlas.**
- Con `confirm = false`, las propuestas que respondan a `drift` y las que aprueben algo en cuarentena
  **siguen pidiendo confirmación** (decisión D3).
- Lo que fija la política se marca con candado. No se propone cambiarlo desde un perfil.
- Si la política fija el agente del asistente, el desplegable queda bloqueado y lo explica.

## 8. Modelo en el núcleo

Un módulo nuevo, `core/src/problems.rs`, reúne lo que hoy está repartido. No sustituye a los
detectores: los consulta.

```rust
pub struct Problem {
    pub id: String,                 // estable mientras dure el problema
    pub kind: ProblemKind,          // los del apartado 3 con estado persistente
    pub level: Level,               // error | warning
    pub subjects: Vec<String>,      // nodos del lienzo implicados
    pub provider: Option<Provider>,
    pub message: String,
    pub note: Option<String>,       // límite o consejo, si lo hay
    pub request: Option<String>,    // petición que se escribe al abrir el asistente
    pub corporate: bool,            // la causa está en la política
    pub actions: Vec<Action>,       // { label, do, … }: solo las válidas ahora, la principal primero
}
```

- `get_problems` devuelve la lista completa. Si el plan no se puede calcular, la lista contiene ese
  fallo (`operation:plan`) en lugar de quedar vacía. `proposal` y `update` viven en su pantalla y no
  entran en la lista. La cuarentena aparece como un único aviso con su número.
- **Las acciones las decide el núcleo.** La interfaz solo las dibuja; así no puede ofrecer una que
  vaya a fallar.
- `Finding` gana un campo que distingue `invalid` de `prerequisite`. No se deduce del texto.
- `Op` gana un motivo tipado (cambió fuera, no es de Reins, no se elimina, es de otro gestor), en
  lugar de comparar frases, y la huella del contenido actual cuando es un conflicto.

Operaciones, en la app y en `reins rpc`:

| Operación | Qué hace |
|---|---|
| `get_problems(probes)` | Los problemas con sus acciones |
| `check_problems(ids, probes)` | Vuelve a detectar: resuelto, falta aplicar, falta probar o pendiente |
| `compare_target(id)` | Lo que hay en el disco, lo que escribiría Reins y la huella comparada |
| `take_over_drift(id, expected_sha256)` | Sustituir o quitar igualmente (4.2); exige la huella mostrada |
| `claim_unmanaged(id, expected_sha256)` | «Usar la de Reins» (4.3) |
| `forget_managed(id)` | «Dejarlo y no gestionarlo» (4.2) |
| `set_instructions_file(id, file)` | Cambia o quita la referencia a un archivo que no existe (4.5) |
| `assistant_evidence(id, attachments)` | Lo que se enviaría al agente, para «Ver lo que se envía» |
| `chat_profile` | Acepta los adjuntos del apartado 5 |
| `reviewer_choice()` | Qué agente revisa y si lo fija la política (4.8) |
| `explain_update(scope, name, commit, agent)` | Informe de 4.9 |
| `open_docs(url)` | Solo en la app: abre la documentación oficial de una lista cerrada |

## 9. Interfaz

- **«Clientes y avisos»** pasa a ser el sitio donde están todos: agrupados en «Impiden aplicar» y
  «Avisos», cada fila con su acción principal y las demás en el menú «⋯».
- **Pieza y panel «Aplicar»** muestran los mismos problemas con las mismas acciones y los mismos
  textos.
- **Una sola acción primaria** por fila. Los verbos son fijos: «Resolver con el asistente» cuando
  hay propuesta, «Diagnosticar con el asistente» cuando hay que averiguar la causa, «Pedir ayuda al
  asistente» cuando es opcional y «… con agente» para los informes.
- Al pulsar, el asistente se abre con el problema adjunto como ficha visible y la petición escrita,
  **sin enviarla**: la persona puede cambiarla. Si hay una propuesta sin guardar, no se pierde.
- **Sin agente disponible,** el botón queda deshabilitado con su motivo; las acciones manuales siguen.
- **Después de guardar,** la tarjeta dice uno de estos resultados: «Resuelto», «Falta aplicar»,
  «Falta volver a probar» o «Sigue pendiente», este último con el motivo.
- No se añaden marcas nuevas al lienzo. «Cambió fuera de Reins» y «Ya existe fuera de Reins»
  comparten el rombo con textos distintos.
- Teclado, foco y textos de estado según `DESIGN.md`.

## 10. CLI

```text
reins problems [--json]                      # lista, con su id y las acciones posibles
reins assistant --problem <id> [mensaje]     # adjunta la evidencia de ese problema
reins drift take-over|forget <id> [--yes]    # sin --yes, solo enseña la diferencia
reins drift claim <id> [--yes]               # usar la de Reins en un destino ajeno
reins library review <id>... --agent <a>     # admite varios
reins library update <skill> --explain       # resumen con agente
```

`reins problems` termina con 2 si algo impide aplicar y con 0 en otro caso.

## 11. Cambios en otras especificaciones

| Documento | Cambio |
|---|---|
| `04-validacion.md` | «Resolver una deriva»: huella exigida, no gestionar y destinos ajenos |
| `05-pantallas.md` | «Clientes y avisos» y sus acciones |
| `09-asistente.md` | Lista de problemas en el contexto, adjuntos y orden de respuesta |
| `11-adopcion.md` | Adoptar un solo elemento desde un problema |
| `17-conflictos.md` | Acciones en todos los sitios donde aparece |
| `18-reglas-asistente.md` | Confirmación obligatoria del apartado 7 y agente bloqueado; orden único para elegir agente |
| `23-importacion-segura.md` | Revisión en lote y resumen de actualizaciones |
| `DESIGN.md` | Texto «Ya existe fuera de Reins» y resultados tras guardar |

## 12. Orden de implementación

El orden solo organiza el trabajo; se implementa todo.

1. Correcciones: carencias 2, 3, 4, 6 y 7.
2. `problems.rs`, motivos tipados y acciones válidas.
3. Ocultación de secretos, con sus pruebas, **antes** de enviar contenido de clientes.
4. Evidencia para el asistente y comprobación posterior.
5. Interfaz: «Clientes y avisos», piezas y «Aplicar».
6. Lote en cuarentena, resumen de actualizaciones y «Corregir».
7. CLI, especificaciones relacionadas y `docs/PRUEBAS.md`.

## 13. Criterios de aceptación

- [x] Cada problema del apartado 3 tiene al menos una acción, y ninguna ofrecida falla por un motivo
      que Reins ya conocía.
- [x] Un archivo que nunca fue de Reins no muestra «Cambió fuera» y se puede resolver desde la app.
- [x] Si el archivo cambia entre comparar y sustituir, no se sustituye.
- [x] «Dejarlo y no gestionarlo» no modifica el archivo.
- [x] «Usar la de Reins» conserva el contenido anterior en el respaldo y «Revertir» lo recupera.
- [x] Un fallo al calcular el plan se ve y no parece «sin cambios».
- [x] El asistente recibe la evidencia del problema pedido y la lista de los demás.
- [x] Con un token en `env`, en una cabecera, en una URL, en texto libre y en el almacén, ninguno
      aparece en la petición. Un archivo con clave privada no se envía.
- [x] Una propuesta con `‹oculto›` no se puede guardar.
- [x] Un contenido del disco que intenta dar órdenes al agente no provoca escrituras sin confirmar,
      tampoco con `confirm = false`.
- [x] La cuarentena respeta el revisor de «Ajustes» y el que fija la política.
- [x] El lote se cancela sin perder lo revisado, y un fallo no detiene el resto.
- [x] El resumen de una actualización corresponde al commit que se instalaría.
- [x] Desde un perfil no se propone cambiar lo que fija la política.
- [x] Sin agentes instalados, todos los problemas conservan una salida manual.
- [x] Tras guardar, el resultado mostrado coincide con volver a detectar.
- [x] Mismo resultado en la app y en el CLI.
- [x] Comprobaciones obligatorias de `AGENTS.md`, cobertura de al menos el 95 % y recorrido en el
      WebKit del sistema, en claro y oscuro. Los agentes de las pruebas son falsos.

## 14. Decisiones

Aprobadas el 2026-12-25 según la columna «Recomendación».

| # | Decisión | Recomendación | Alternativa |
|---|---|---|---|
| D1 | ¿Puede Reins tomar el control de un destino que nunca fue suyo? | **Sí**, con confirmación, comparación y respaldo; nunca sobre enlaces de otro gestor | Solo «Adoptar» o no instalar, como hoy |
| D2 | ¿Se envía al agente contenido leído de los clientes? | **Sí**, solo al pedirlo, con secretos ocultos y «Ver lo que se envía» | No enviarlo: el agente solo ve la versión de Reins |
| D3 | ¿Se exige confirmar cambios externos y cuarentena aunque `confirm = false`? | **Sí**: son contenido ajeno | Respetar la garantía desactivada |
| D4 | ¿El botón envía la petición directamente? | **No**: la deja escrita para revisarla | Enviar al pulsar, con un clic menos |
| D5 | ¿Límite de skills en una revisión en lote? | **Sin límite**, indicando antes cuántas llamadas hará | Un máximo fijo, por ejemplo 10 |

## 15. Fuera de alcance

- Resolver problemas en segundo plano o sin que la persona lo pida.
- Instalar programas, clientes o plugins.
- Reparar archivos de configuración ilegibles.
- Combinar automáticamente los cambios propios de una skill con su versión nueva.
- Que el agente use herramientas o lea archivos por su cuenta: solo recibe lo que Reins le envía.

## 16. Concretado al implementar

- **Las decisiones sobre un archivo se confirman en la comparación.** «Sustituir», «Quitarlo
  igualmente» y «Usar la de Reins» abren siempre el cajón con la diferencia; el botón de ese cajón es
  la confirmación y envía la huella de lo que se ve. Si el archivo cambió, no se hace nada y se
  vuelve a comparar.
- **Un enlace sustituido por una carpeta, o al revés,** se resuelve a mano: Reins dice qué hay,
  ofrece «Mostrar en Finder» y vuelve a comprobar. Es la única situación de `drift` sin botón que la
  cierre, porque lo que hay puede ser de otro gestor.
- **El problema sigue adjunto** en los mensajes siguientes hasta quitar su ficha o resolverlo, y su
  evidencia se vuelve a leer en cada envío.
- **Una conversación que incluyó contenido de un cliente** pide confirmación en todas sus
  propuestas posteriores, no solo en la primera.
- **«Ver lo que se envía»** enseña el texto exacto de la evidencia, ya con los secretos ocultos.
