# 20 · Vista de pieza

Estado: aprobada el 2026-12-02 con todas las recomendaciones de la propuesta
`docs/design/proposals/2026-12-02-vista-pieza.md` (diseño, decisiones D1–D14 y criterios de
aceptación). Esta spec fija el comportamiento y el contrato entre la interfaz y el núcleo; la
propuesta es la referencia visual y de interacción. Sustituye al Inspector de `16-lienzo.md`.

## Qué cambia

- Un clic (o `Intro`) en un nodo abre la **vista de pieza** (`PieceView`): un panel ancho a la
  derecha (640 px desde 1280 de ancho, 560 px entre 1100 y 1279), expandible a pantalla completa
  y en pantalla completa por defecto por debajo de 1100 px. Ya no hay ficha intermedia.
- Una sola vista por pieza, se entre por donde se entre: lienzo, vista de lista, «Ir a…»,
  Ajustes del perfil, asistente, panel Aplicar o un grupo.
- **Una sola fuente por pieza:** el archivo de la pieza es el editor; los campos son su
  cabecera, sincronizada en los dos sentidos **por el núcleo**. La interfaz nunca serializa
  YAML ni TOML.
- **Guardado por pieza**, explícito («Guardar» o `⌘S`), atómico y siempre con respaldo
  (`backups/piece-<marca>/`). Lo que el cliente recibe como copia o archivo generado no
  cambia hasta aplicar; lo que el cliente ya usa **directamente desde el catálogo** (una skill
  enlazada, el script de un hook, un bloque de instrucciones enlazado o importado) cambia al
  guardar, y la vista lo avisa antes (ver «Archivos en vivo»).
- El Editor completo pasa a llamarse **Ajustes del perfil**: sus pestañas de piezas son listas
  cuyas filas abren la vista de pieza; se retiran sus formularios de subagente, MCP, hook y skill.
  Se quedan General, Variables y Avanzado.

## Pestañas por tipo

| Tipo | Pestañas |
|---|---|
| Subagente, skill, MCP, hook | Archivo · En este perfil · Lo que se escribe |
| Bloque de instrucciones | Archivo · Lo que se escribe |
| Agente principal | Ajustes · Lo que se escribe |
| Nodo «Instrucciones», grupo de skills o de hooks | Lista (sin pie de guardado) |
| Pieza corporativa en un perfil personal, pieza «Fuera de Reins», plugin | Solo lectura |
| Conflicto (etiqueta de arista) | Ficha de conflicto |

- **Archivo:** campos de la cabecera arriba; el cuerpo en el editor (`CodeEditor`). «Texto
  completo» enseña el archivo entero. Lo que el archivo tiene y la vista no sabe editar se lista
  en «Otros campos del archivo · se editan en el texto».
- **En este perfil:** solo afecta a este perfil (entrada de la composición): clientes de
  destino, conexiones, delegación y modelo que sustituye.
- **Lo que se escribe:** los destinos del plan de esa pieza con su estado («Al día»,
  «Actualizar al aplicar», «Cambió fuera de Reins») y la comparación con el disco.

## Decisiones aplicadas (D1–D14)

| Id | Decisión |
|---|---|
| D1 | Sin globo al pasar el puntero por un nodo |
| D2 | El modelo de «Archivo» edita el archivo. «Sustituirlo solo aquí» está en «En este perfil» y se **deshabilita** si el subagente tiene archivo nativo para ese cliente: el núcleo instala el archivo nativo tal cual y no aplica la sustitución (comprobado en `render::agent_target`) |
| D3 | Con `claude.md` y `codex.toml`, selector «Claude Code · Codex» sobre los campos; si las descripciones difieren, nota «Es distinta en Codex» con «Usar esta en los dos» |
| D4 | Los demás archivos de una skill, en solo lectura (con «Mostrar en Finder») |
| D5 | Pieza compartida por varios perfiles: aviso en el pie, sin confirmación extra |
| D6 | Respaldo siempre en el guardado manual |
| D7 | Catálogo y vista a la vez solo si el lienzo libre queda ≥ 360 px; si no, se pliega el catálogo |
| D8 | Desde Ajustes del perfil, se cierra la hoja y se abre la vista con «← Ajustes del perfil» |
| D9 | `Esc` en pantalla completa: primero vuelve al panel, después cierra |
| D10 | «Ajustar» de una propuesta del asistente que toca una sola pieza abre su vista con el texto propuesto como cambios sin guardar |
| D11 | En una deriva de un archivo instalado tal cual, además de «Sustituir», «Traer lo del disco a la pieza» (carga el texto del disco como cambios sin guardar). Desde la spec 24 se llama «Conservar el cambio» y «Sustituir» se confirma en la comparación |
| D12 | Se recuerda el modo (panel o pantalla completa) durante la sesión; por debajo de 1100 px, siempre pantalla completa |
| D13 | Abrir desde el catálogo una pieza que el perfil no usa: más adelante |
| D14 | Sin atajo de pantalla completa |

## Contrato con el núcleo

Módulo `core/src/piece.rs`; fachada en `lib.rs`; comandos de Tauri con el mismo nombre. El
destino `target` es el id de un perfil o `@policy`, como en `edit_composition`.

### Tipos (JSON tal como llega a la interfaz)

```text
PieceKind      = "agent" | "skill" | "mcp" | "hook" | "instructions"
FileFormat     = "frontmatter"          // Markdown con cabecera YAML: claude.md, SKILL.md
               | "toml"                 // claves TOML: agent.toml, codex.toml, mcp/<n>.toml, hook.toml
               | "markdown"             // sin cabecera: bloque de instrucciones
               | "script"               // script de un hook
               | "text"                 // otro archivo de una skill (solo lectura)

PieceFile {
  id: string            // "claude" | "codex" | "agent" | "skill" | "mcp" | "hook" | "script"
                        // | "instructions" | ruta relativa (archivos extra de una skill)
  label: string         // «claude.md · Claude Code», «SKILL.md», «check.sh»…
  path: string          // ruta absoluta
  format: FileFormat
  body_key: string|null // en "toml", la clave cuyo valor es el cuerpo:
                        // codex.toml → developer_instructions; agent.toml → instructions
  text: string          // contenido completo
  hash: string          // SHA-256 de text
  editable: boolean
  literal: boolean      // el cliente recibe este archivo tal cual (sin inyecciones): permite D11
  live: boolean         // un cliente ya usa este archivo directamente desde el catálogo:
                        // guardarlo surte efecto al momento (ver «Archivos en vivo»)
}

PieceDoc {
  kind: PieceKind
  name: string
  source: "own" | "corporate"       // catálogo del que sale
  editable: boolean
  readonly_reason: string|null      // «Lo decide la política «Acme». Tu perfil no puede cambiarlo.»
  files: PieceFile[]                // el principal primero
  usage: object|null                // entrada en la composición de target (AgentUse, o dónde
                                    // está conectada una skill/MCP/hook); null si no la usa
  used_by: string[]                 // nombres de OTROS perfiles personales que usan la pieza
  model_override: { claude: boolean, codex: boolean }  // D2: si «Sustituirlo solo aquí» aplica
  personal_version: boolean         // pieza corporativa con otra personal del mismo nombre
}

FieldsReport {
  values: { [key: string]: string | number | boolean | string[] }  // claves de primer nivel
  body: string                      // el cuerpo según el formato
  error: { line: number, message: string } | null  // cabecera ilegible: campos en solo lectura
}

PieceWrite { id: string, text: string, expected_hash: string }

PieceSaveOutcome {
  saved: boolean
  changed: string[]                 // ids cuyo archivo cambió desde que se leyó (no se escribió nada)
  backup: string|null               // carpeta del respaldo
  policy_archived: boolean          // se archivó una versión de la política
  live: boolean                     // algún archivo guardado ya lo usaban los clientes
  warnings: string[]                // pasos posteriores que fallaron tras guardar (índice de
                                    // la biblioteca, versión de la política): lo guardado se queda
}
```

### Operaciones

| Comando | Qué hace | Errores |
|---|---|---|
| `read_piece(target, kind, name)` → `PieceDoc` | Lee la pieza del catálogo que le corresponde en `target` (propio o corporativo) con su uso y quién más la usa | La pieza no existe o el nombre no es válido |
| `piece_fields(format, body_key, text)` → `FieldsReport` | Campos de la cabecera y cuerpo. Nunca falla por una cabecera rota: la informa en `error` | — |
| `patch_piece_text(format, body_key, text, key, value)` → `string` | Texto nuevo con la clave cambiada (`value` null la quita), conservando orden, comentarios y claves desconocidas (YAML con edición por líneas; TOML con `toml_edit`) | Cabecera ilegible |
| `set_piece_body(format, body_key, text, body)` → `string` | Texto nuevo con el cuerpo sustituido y la cabecera intacta | Cabecera ilegible |
| `save_piece(target, kind, name, writes, edits, force)` → `PieceSaveOutcome` | Valida cada archivo con las mismas reglas que al cargar la pieza; si algún `expected_hash` no coincide con el disco y `force` es falso, no escribe nada y devuelve `changed`. Si no, copia los archivos que sobrescribe a `backups/piece-<marca>/`, escribe todos de forma atómica (todo o nada) junto con los cambios de «En este perfil» (`edits`: operaciones de `edit_composition`, validadas antes de escribir; si guardarlas falla, se restauran los archivos), actualiza el índice de la biblioteca si es una skill y archiva una versión de la política si la pieza es del corporativo y `target` es `@policy` | Pieza de solo lectura en `target`; archivo inválido (con el motivo); id que no pertenece a la pieza |

`edit_composition` gana dos operaciones para «En este perfil» (H4):

```text
{ op: "set_providers", kind, name, providers: Provider[] | null }   // null: todos
{ op: "set_model", name, provider, model: string|null, effort: Effort|null }
```

`set_model` se niega si el subagente tiene archivo nativo para ese cliente (D2). La interfaz lo
sabe antes por `model_override`.

## Reglas

- La vista nunca escribe en los archivos de los clientes; guardar solo escribe en el
  catálogo (y, con «En este perfil», en la composición). Aplicar sigue en el panel Aplicar.
- **Archivos en vivo:** una skill se instala como enlace a su carpeta del catálogo, un bloque
  de instrucciones único como enlace (y varios, en Claude Code, como `@importaciones`), y un
  hook ejecuta su script desde el catálogo. Si los clientes ya usan esa pieza, guardarla cambia
  al momento lo que leen o ejecutan. La pestaña «Archivo» lo dice con una nota («Los clientes
  ya usan este archivo: el cambio surte efecto al guardar») y, tras guardar, el pie dice
  «Guardado: ya está activo en los clientes» en lugar de «falta aplicar».
- **Contención en el catálogo:** todo archivo que la vista lee o escribe está dentro de la
  carpeta de su pieza en el catálogo, tras resolver `..` y enlaces. Un script de hook cuyo
  comando apunta fuera de la carpeta del hook no se lista ni se puede guardar; el respaldo se
  construye solo con componentes normales de la ruta. Los nombres de pieza de todas las
  operaciones de composición son kebab-case.
- **Orden del guardado:** primero se valida la pieza (solo lectura, ids, archivos, huellas);
  después, los cambios de «En este perfil»; solo entonces se escribe. Justo antes de escribir se
  vuelve a comparar cada archivo con lo leído. Las escrituras al catálogo se serializan dentro
  de la app y cada temporal es único.
- **Respaldos:** `backups/` se crea con permisos 0700 y cada archivo respaldado con 0600 (pueden
  contener tokens de MCP o hooks). Se conservan los 20 respaldos `piece-*` más recientes.
- Un solo panel no modal a la vez: vista de pieza, asistente, Aplicar o archivos. Salir con
  cambios sin guardar pide elegir: «Seguir editando», «Descartar» o «Guardar».
- Piezas corporativas en un perfil personal: solo lectura, con el motivo. En el ámbito de la
  política son editables con la misma vista.
- Estado «Cambió mientras editabas»: «Ver las dos versiones», «Recargar y perder mis cambios» y
  «Guardar encima» (`force`).

## Pruebas de aceptación

Las de la propuesta (§15), en el WebKit del sistema y con las comprobaciones obligatorias del
repositorio (cobertura ≥ 95 %).
