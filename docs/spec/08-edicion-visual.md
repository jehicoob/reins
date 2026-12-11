# 08 · Edición visual (0.2)

La interfaz deja de depender del TOML. Los formularios editan un perfil estructurado y
el núcleo lo valida y lo guarda; el TOML queda como **vista avanzada**.

## Pantallas nuevas o cambiadas

| Pantalla | Cambio |
|---|---|
| **Perfiles** (nueva) | Lista con el activo destacado. Acciones: crear, duplicar, activar, exportar, importar, eliminar. Importar política corporativa. |
| **Editor de perfil** (sustituye a "Capa personal") | Pestañas: General, Subagentes, MCP, Skills, Avanzado y Asistente. |
| **Biblioteca** (nueva) | Skills disponibles, perfiles que las usan, origen y huella. Añadir desde carpeta o `.zip`; eliminar las que no se usan. |
| Resumen, Configuración, Cambios, Inventario | Sin cambios de comportamiento; muestran el perfil activo por su nombre. |

## Formularios del editor

**General**
- Instrucciones (texto multilínea).
- Orquestador por provider: modelo (lista de alias conocidos y texto libre) y esfuerzo.
- Delegación: activada o desactivada; Claude Code delega en Codex.

**Subagente**
- Nombre (se convierte a kebab-case mientras se escribe y se valida al momento).
- "Cuándo usarlo" (`description`), con un ejemplo de redacción.
- Instrucciones.
- Providers donde se instala (casillas).
- Modelo y esfuerzo por provider.

**Servidor MCP**
- Nombre y transporte (HTTP o stdio).
- HTTP: URL `https://` y **nombre** de la variable del token. Nunca se pide el valor.
- stdio: ejecutable, argumentos (uno por línea) y variables que se reenvían.

**Skills**
- Lista de skills del perfil, elegidas de la biblioteca.
- "Añadir desde carpeta" o "Añadir desde .zip": importa a la biblioteca y la añade al perfil.

**Avanzado**
- El editor TOML de 0.1, con validación. Guardar desde los formularios regenera el TOML,
  así que se pierden los comentarios escritos a mano; la vista avanzada lo advierte.

## Reglas

- Toda escritura pasa por el núcleo: la interfaz envía el perfil completo y el núcleo lo
  valida con las mismas reglas que el CLI.
- Los errores se muestran junto al campo que los causa, no solo en un aviso general.
- Guardar un perfil no aplica nada: el aviso tras guardar lleva a «Cambios».
- Diálogos nativos solo para elegir archivos y carpetas (`tauri-plugin-dialog`); las
  confirmaciones siguen en línea.

## CLI equivalente

`reins profile list|create|activate|export|import|delete` y
`reins library add <carpeta|zip>|list|remove`, con `--json`.
