# Especificación

Primer entregable de Reins. Cada documento se redacta y aprueba antes de implementar
la parte correspondiente.

| Documento | Pregunta que responde | Estado |
|---|---|---|
| `01-capacidades.md` | ¿Qué soporta cada provider (Claude Code, Codex) y qué se traduce, degrada o no existe? | redactado (0.1) |
| `02-perfil-harness.md` | ¿Cómo se declaran orquestador, roles, modelos, providers y delegaciones? | redactado (0.1) |
| `03-capas-precedencia.md` | ¿Cómo se combinan las capas corporativa, de proyecto y personal, y qué se impone o solo se recomienda? | redactado (0.1) |
| `04-validacion.md` | ¿Qué se valida de forma estática y qué requiere una comprobación real en el cliente? | redactado (0.1) |
| `05-pantallas.md` | ¿Qué pantallas existen y qué muestra cada una? | redactado (0.1) |
| `06-arquitectura.md` | ¿Cómo se reparten núcleo, CLI y aplicación Tauri, y en qué plataformas? | redactado (0.1) |
| `07-perfiles.md` | ¿Cómo se crean, activan, exportan e importan perfiles y políticas, y dónde viven las skills? | implementado (0.2) |
| `08-edicion-visual.md` | ¿Cómo se configura todo desde formularios, sin editar archivos? | implementado (0.2) |
| `09-asistente.md` | ¿Cómo propone un agente instalado cambios de perfil de forma segura? | implementado (0.2; conversación en 0.6) |
| `10-variables-entorno.md` | ¿Dónde viven los valores de las variables y cómo se detectan las que faltan? | implementado (0.3) |
| `11-adopcion.md` | ¿Cómo se adopta la configuración existente y se gestionan los hooks? | implementado (0.3) |
| `12-versionado.md` | ¿Cómo se versiona la política, se recupera una versión anterior y se evita importar una más antigua? | implementado (0.4) |
| `13-explorador-y-subagentes.md` | ¿Cómo se ve el contenido de cada pieza y se editan subagentes y MCP sin conocer los formatos nativos? | implementado (0.5) |
| `14-mapa-y-pruebas.md` | ¿Cómo se ve de un vistazo qué recibe cada cliente y cómo se comprueba que lo cargó? | implementado (0.6); el mapa lo sustituye el lienzo (16) |
| `16-lienzo.md` | ¿Cómo se ve, se recorre y se ordena la estructura del harness sin saturar la pantalla? | implementado (0.7) |
| `17-conflictos.md` | ¿Cómo se detectan las piezas que se pisan o interfieren antes de aplicar? | implementado (0.7) |
| `18-reglas-asistente.md` | ¿Cómo se personaliza lo que el asistente comprueba y cómo propone? | implementado (0.7) |
| `19-perfiles-modulares.md` | ¿Cómo se arma una configuración eligiendo y conectando piezas de un catálogo, con varios perfiles personales y corporativos, sin depender de carpetas externas? | implementado (2026-12-02) |
| `20-vista-pieza.md` | ¿Cómo se ve y se edita una pieza desde un solo sitio? | implementado (0.7) |
| `21-windows-y-wsl.md` | ¿Cómo funciona Reins en Windows y con cada distribución de WSL2? | implementado (0.7) |
| `22-distribucion-y-actualizaciones.md` | ¿Cómo se publica Reins y cómo se actualiza la app? | implementado (0.7) |
| `23-importacion-segura.md` | ¿Cómo se importa sin perder nada en silencio, se recuerdan las decisiones y se actualiza lo importado? | implementado (0.8) |
| `24-resolucion-de-problemas.md` | ¿Qué se ofrece ante cada problema, cuándo interviene un agente y cómo se sabe que quedó resuelto? | implementado (0.8) |
| `25-idioma-y-tamano.md` | ¿En qué idioma hablan la app, el CLI y lo que Reins escribe, y cómo se ajusta el tamaño de la interfaz? | implementado (0.8) |

## Plan de versiones

- **0.1** (entregada): núcleo, CLI y aplicación; capas en archivos TOML.
- **0.2** (entregada): perfiles y política exportables e importables, biblioteca,
  importación desde carpeta, ZIP, URL y GitHub, plugins de Claude Code, validación por capas
  con cuarentena, revisión y limpieza con agente, ajustes de seguridad, edición visual y
  asistente de perfiles.
- **0.3** (entregada): adopción de la configuración existente, variables de entorno,
  hooks gestionados, MCP y subagentes con fidelidad completa y edición de la política.
- **0.4** (entregada): versiones de la política con historial local, comparación,
  restauración, exportación de cualquier versión y aviso de degradación.
- **Más adelante**: verificación real de carga en cada cliente, comandos de plugins,
  configuración gestionada corporativa, capa de proyecto, OpenCode, firma de
  paquetes, distribución de políticas desde un servidor, Windows con WSL2.

## Fuentes de partida

- Pruebas y documentación del instalador anterior (comportamiento de instalación).
- `ai-workbench`: configuración personal real usada como caso de prueba.
- NearProd: patrón de núcleo único con CLI, UI y reglas en el dominio.
