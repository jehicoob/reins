# Importación completa, revisable y actualizable

Amplía `07-perfiles.md` («Añadir una skill a la biblioteca»). Sale de importar un paquete real
de 91 skills y 10 plugins: el flujo estaba bien planteado, pero perdía cosas sin decirlo,
repetía decisiones ya tomadas y no permitía actualizar.

**Regla general:** Reins no descarta nada en silencio. Lo que no importa, lo dice; lo que
importa con menos de lo que tenía, también.

## 1. Qué se detecta

- Se recorre **todo el árbol**, con los límites de tamaño y número de archivos de siempre. No se
  entra en una skill ya encontrada, en `node_modules` ni en carpetas ocultas; si una carpeta
  oculta contiene skills (`.claude/skills`), se avisa y se indica cómo importarlas.
- Cada carpeta con `.claude-plugin/plugin.json` es un **plugin**, esté en la raíz o más abajo.
  Cada skill pertenece al plugin más cercano que la contiene.
- Un nombre repetido dentro de la misma importación se omite con aviso: gana la carpeta más cercana a
  la raíz (y, a igual profundidad, la primera por ruta), porque las copias de una extensión pueden
  venir incompletas.
- `only` y `exclude` eligen skills por nombre o por carpeta. `skills_only` deja fuera los
  subagentes y MCP de los plugins. De un plugin sin ninguna skill elegida (teniéndolas) tampoco
  se traen sus subagentes ni sus MCP.
- Si GitHub devuelve una lista de archivos recortada (`truncated`), la importación se rechaza:
  importar una parte parecería un éxito.

## 2. Plugins

Se leen los componentes de su carpeta y los que declara `plugin.json` (`agents`, `mcpServers`).

- **Subagentes** (solo archivos `.md`): conservan los campos de su cabecera (`tools`, `disallowedTools`,
  `maxTurns`…) en `extra.claude`. Perder `tools` convertiría un subagente de solo lectura en uno
  con todas las herramientas. Si la cabecera tiene una estructura que Reins no puede conservar,
  el subagente **no se añade** y se dice. Cada archivo se analiza por separado: solo se deja
  fuera el que las reglas bloquean, y lo que piden revisar queda como nota.
  La excepción son `permissionMode`, `mcpServers` y `hooks`: Claude Code los ignora en los
  subagentes de un plugin por seguridad, pero valdrían en los propios, que es donde Reins los
  instala. Se quitan y se dice.
- **MCP**: igual que antes, sin secretos. Se omite, con nota, el que ejecuta archivos del plugin
  (`${CLAUDE_PLUGIN_ROOT}`), porque Reins no los copia.
  La orden o la dirección pasa por las mismas reglas que un script: si la bloquean, se omite. Se
  avisa si pone el valor de una variable en la dirección o en los argumentos.
- De cada pieza añadida se enseña, en la vista previa y al importar, qué ejecuta o a dónde se
  conecta, qué variables recibe y qué herramientas y campos conserva.
- **No se instalan** hooks, comandos, servidores LSP, estilos de salida, temas ni monitores. Se
  avisa siempre, con los eventos de los hooks, también cuando se declaran en `plugin.json`. Un
  hook ajeno se ejecuta solo, en cada prompt o herramienta: quien lo necesite instala el plugin
  de forma nativa en Claude Code.

### Skills que dependen de su plugin

Una skill que usa `${CLAUDE_PLUGIN_ROOT}` o rutas `../` hacia archivos que existen fuera de su
carpeta no funciona sola, y esos archivos no se han analizado. Queda en cuarentena con la regla
`external-files`, con cualquier nivel de exigencia. Si solo se importó o actualizó una carpeta,
se comprueba contra la lista de archivos del repositorio o contra la carpeta del equipo de la que
salió.

## 3. Reglas de análisis

| Regla | Dónde | Gravedad |
|---|---|---|
| `remote-exec`: descargar o decodificar y ejecutar (`curl … \| sh`, `bash <(curl …)`, `iwr … \| iex`, `curl -o x … && sh x`), también en varias líneas | todo menos documentos | bloquea |
| `remote-exec`, `destructive`, `credentials` | documentos (`.md`, `.txt`) | revisar |
| `injection`: frases que intentan manipular al agente, también partidas en dos líneas | todo | bloquea |
| `hidden-text`: caracteres de control, que cambian el orden o que esconden texto | contenido y nombres de archivo | bloquea |
| `binary`: lo que no es texto ni una imagen, fuente, audio o vídeo reconocido | todo | revisar |
| `external-files` (apartado 2) | todo | revisar, siempre |

Un `SKILL.md` son instrucciones que el agente obedece: que la orden esté en prosa no la hace
inofensiva. En documentos es «revisar» y no «bloquear» porque una guía legítima puede citarla.
**Ninguna codificación desactiva las reglas.** Un intérprete ejecuta igual un script con un byte
que no es UTF-8, así que se analiza sustituyendo lo ilegible; UTF-16 se convierte. Un formato solo
se da por inerte si coinciden su extensión y sus primeros bytes. Los caracteres de ancho cero se
quitan antes de comparar.

Las reglas buscan patrones: no detectan, por ejemplo, una descarga y su ejecución separadas en
líneas independientes de un documento.

La red y los dominios no se señalan en documentos: casi toda documentación los menciona.

## 4. Decisiones que se recuerdan

Al aprobar se guarda en el índice qué hallazgos se aceptaron, cuándo y, si se da, un motivo
(por ejemplo, «ver AUDITORIA.md»). Un hallazgo aceptado se identifica por regla, archivo y
**huella del contenido de ese archivo**, y vale hasta la gravedad con la que se aceptó.

- Reimportar lo mismo no vuelve a cuarentena.
- Si un archivo cambia, sus hallazgos vuelven a pedir decisión; los de los demás quedan marcados
  «ya aceptado».
- Eliminar la skill olvida la decisión.

Importar dos veces el mismo contenido pendiente no crea dos elementos. Los identificadores de
cuarentena son únicos aunque coincidan nombre y segundo.

Los hallazgos se muestran agrupados por regla y archivo, con sus líneas y los
fragmentos que los causan (qué dominio, qué comando). El CLI y la app
permiten aprobar varias skills a la vez; el motivo se aplica a todas.

## 5. Vista previa

`dry_run` calcula lo mismo sin escribir nada: por cada skill, si se instalaría, iría a
cuarentena o se omitiría y por qué, con sus hallazgos y licencia; y qué subagentes y MCP se
añadirían. No lanza la revisión con agente. La app muestra la vista previa y deja elegir.

**Se instala lo que se enseñó.** El informe lleva la huella del contenido (`content_sha256`) y la
importación la devuelve en `expected_sha256`: si el origen cambió entretanto, no se importa nada y
hay que volver a mirarlo. El CLI escribe a la vista los caracteres de control de los textos ajenos.

Las descargas son solo por `https`, también tras una redirección, tienen un tiempo máximo y se
pueden cancelar. El índice de la biblioteca se escribe con un cerrojo entre procesos, que no se
retiene mientras se descarga o se revisa.

## 6. Procedencia, licencia y actualizaciones

De cada skill se guarda:

- `license`: la del archivo de licencia más cercano (de la skill hacia la raíz) o, si no se
  reconoce, la de la cabecera o la del plugin. Sin licencia, se dice.
- `origin`, si viene de GitHub: dueño, repositorio, referencia pedida, **commit** y ruta. La
  descarga se hace por ese commit, no por la rama. Si no se puede averiguar, se importa y se avisa.
- `upstream_sha256`: huella del contenido original, para distinguir cambios propios y ajenos.

`library outdated` compara el contenido de cada skill con el de su rama; una skill fijada a un
commit se compara con la rama principal. Solo lee. `library update <skill>` enseña las
diferencias y, al aplicar, instala **ese mismo commit** aunque la rama haya avanzado. Pasa por las mismas reglas: si hay hallazgos nuevos queda en
cuarentena y la versión instalada sigue en uso. Si la skill tiene cambios propios se niega,
salvo que se pida descartarlos.

Una skill importada con «reemplazar» o por actualización recuerda en cuarentena que sustituye a
la instalada, y al aprobarla lo hace.

**«Resumir cambios con agente»** (`library update <skill> --explain`) da un informe de esas mismas
diferencias, del commit que se enseñó: qué cambia, riesgos, qué cambios propios se pierden y una
recomendación. No instala nada ni cambia las reglas anteriores.

En la cuarentena, **«Revisar N con agente»** revisa las seleccionadas de una en una, dice antes
cuántas llamadas hará, se puede cancelar sin perder lo revisado y un fallo no detiene el resto.

## 7. Programas necesarios

Igual que con las variables, se detectan los ejecutables que piden los MCP y los hooks
(**necesarios**) y los scripts y bloques de shell de las skills (**orientativos**: extensión,
`#!` y una lista conocida: `bun`, `uv`, `node`, `docker`, `adb`…). Se buscan en el mismo `PATH`
que usa Reins para los clientes. Aparecen en «Variables», en `reins env list` y en las notas de
una importación; si falta el de un MCP o un hook, el estado da un aviso.

## 8. Privacidad de los clientes

```toml
[privacy]
disable_telemetry = true
disable_reports = true
disable_nonessential_traffic = true
```

| Ajuste | Claude Code (`settings.json`, `env`) | Codex (`config.toml`) |
|---|---|---|
| `disable_telemetry` | `DISABLE_TELEMETRY = "1"` | `analytics.enabled = false` |
| `disable_reports` | `DISABLE_ERROR_REPORTING = "1"` | `feedback.enabled = false` |
| `disable_nonessential_traffic` | `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = "1"` | no existe |

Se escriben en la configuración del cliente y no en la shell, para que valgan también al abrirlo
desde el Dock. Basta con que **una** capa lo pida: un perfil puede ser más privado que la
política, nunca menos. `false` equivale a no decir nada, porque Claude Code apaga el envío con
cualquier valor no vacío, incluso `0`. `disable_nonessential_traffic` también corta las
actualizaciones automáticas y otras funciones de Claude Code, y la interfaz lo avisa.

## Fuera de alcance

Copiar plugins enteros, traducir sus hooks y comandos, declarar programas a mano, actualizar
skills importadas desde carpetas o `.zip` y actualizar varias de una vez.
