# 06 · Arquitectura

## Piezas

```text
reins/
  Cargo.toml            workspace
  rust-toolchain.toml   versión exacta de Rust
  core/                 crate `reins-core`: librería + binario CLI `reins`
  app/                  aplicación Tauri
    src/                interfaz React + TypeScript
    src-tauri/          crate `reins-app`: expone el núcleo como comandos Tauri
```

Un solo núcleo. El CLI y la aplicación son dos fachadas finas sobre las mismas funciones:
`detect`, `status`, `plan`, `apply`, `rollback` y `validate`.

## Módulos del núcleo

| Módulo | Responsabilidad |
|---|---|
| `paths` | Resuelve carpetas de usuario y de cada provider (respeta `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `REINS_HOME`) |
| `layer` | Lee y valida un archivo de capa |
| `merge` | Combina capas y produce la configuración efectiva con origen y anulaciones |
| `detect` | Detecta binarios y carpetas de cada provider |
| `inventory` | Lee lo instalado en cada provider |
| `render` | Traduce la configuración efectiva a contenido nativo por provider |
| `plan` | Compara lo deseado con el disco y el estado, y produce operaciones |
| `apply` | Respaldo, escritura atómica, registro de estado y reversión |
| `state` | Lee y escribe `state.json` |

## Decisiones

- **TOML para las capas:** admite comentarios y es el formato de Codex.
- **`toml_edit`** para modificar `config.toml` conservando comentarios y orden.
- **`serde_json` con `preserve_order`** para modificar `~/.claude.json` y
  `settings.json` sin reordenar claves ajenas.
- **Sin YAML:** el frontmatter se genera con cadenas entre comillas dobles (válidas en
  YAML) y se lee con un analizador mínimo de `clave: valor`, suficiente para `name` y
  `description`.
- **Pruebas** contra un directorio personal temporal (`--home`); nunca contra la
  configuración real.

## Plataformas

macOS y Linux en 0.1. Windows con WSL2 queda especificado como trabajo futuro: la
aplicación de Windows tendría que leer las carpetas de cada distribución WSL además de
las de Windows.

## Ampliación prevista en 0.2

| Módulo nuevo | Responsabilidad |
|---|---|
| `profile` | Listar, crear, guardar, activar y eliminar perfiles; migrar desde 0.1 |
| `library` | Importar skills desde carpeta o `.zip`, con huella, y resolverlas por nombre |
| `bundle` | Exportar e importar paquetes `.reins` con las comprobaciones de seguridad |
| `assistant` | Construir el prompt, ejecutar el agente con límite de tiempo y extraer el perfil |

Dependencias nuevas, cada una con un motivo concreto: `zip` para los paquetes y
`tauri-plugin-dialog` para elegir archivos y carpetas desde la aplicación. Los módulos
actuales (`merge`, `render`, `plan`, `apply`) no cambian: el perfil activo se carga como
capa personal.
