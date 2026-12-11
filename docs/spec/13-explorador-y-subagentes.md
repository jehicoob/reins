# 13 · Explorador de archivos, subagentes legibles y MCP guiado

Pregunta que responde: ¿cómo ve una persona, técnica o no, qué contiene cada pieza del
harness y cómo la edita sin conocer los formatos nativos?

## Explorador de archivos

Skills, subagentes con archivo nativo y la biblioteca muestran un botón «Ver archivos»
que despliega, bajo la fila, un explorador en dos paneles:

- **Árbol** de la carpeta (o el archivo único) a la izquierda.
- **Vista previa** a la derecha:
  - Markdown renderizado; si tiene frontmatter, sus campos se muestran como una ficha
    (`name`, `description`, `model`…) encima del cuerpo.
  - Texto plano y scripts en monoespaciada con números de línea, con colores de sintaxis
  para los lenguajes que incluye prism-react-renderer (Python, JavaScript/TypeScript,
  JSON, YAML, Markdown, Rust, Go, SQL…); el resto, sin colores.
  - Binarios: solo tipo y tamaño.
- **«Mostrar en Finder / Explorador / gestor de archivos»** abre la carpeta en el
  explorador del sistema (`open -R` en macOS, `explorer /select,` en Windows y
  `xdg-open` sobre la carpeta en Linux).

Límites: solo lectura; el árbol no sigue enlaces simbólicos ni sale de la raíz; como
máximo 2 000 entradas y 8 niveles; la vista previa lee hasta 512 KiB y avisa si trunca.

## Subagentes con archivo nativo

La adopción guarda los subagentes existentes como archivos nativos que se instalan tal
cual (ver `11-adopcion.md`). Para que el formulario no muestre campos vacíos:

1. Al editar un subagente con archivos nativos, Reins **lee** esos archivos y rellena el
   formulario: descripción, instrucciones, modelo y esfuerzo por cliente.
2. El resto de campos nativos (`tools`, `skills`, `sandbox_mode`…) se conservan como
   campos adicionales por cliente (`extra`) y se muestran en una lista de solo lectura.
3. Si las instrucciones o la descripción difieren entre Claude Code y Codex, la versión
   de Claude Code pasa a ser la común y la de Codex se conserva en sus campos
   adicionales (`developer_instructions`, `description`), con un aviso.
4. Al **aceptar**, el subagente deja de usar el archivo nativo y Reins genera los
   archivos desde el formulario. Como siempre, el cambio se ve en «Cambios» antes de
   aplicarse. **Cancelar** no toca nada.
5. Si el archivo tiene una estructura que Reins no sabe convertir (mapas anidados en el
   frontmatter, TOML ilegible), el formulario lo dice, muestra el archivo y mantiene el
   modo nativo.

El lector de frontmatter admite pares `clave: valor`, escalares en varias líneas
(planos, entre comillas, `|` y `>`), listas en bloque (`- x`) y en línea (`[a, b]`),
`true`/`false` y enteros. Cualquier otra estructura se marca como «anidada».

## Modelo y esfuerzo

- El modelo se elige de una lista: primero «No cambiar» (agente principal) o «Heredar»
  (subagente) con el valor real que se usaría y su origen; después los alias de Claude
  Code con una línea de ayuda (`opus`, `sonnet`, `haiku`, `fable`); después los modelos
  usados en la configuración del equipo; y «Otro identificador…» para texto libre.
- El valor heredado sale del núcleo (`resolve::native_defaults`): el valor actual de
  `~/.claude/settings.json` y `~/.codex/config.toml` o, si Reins ya gestiona esa clave, el
  que había antes de Reins. La política corporativa gana sobre el perfil y la cadena
  completa se ve con «ver de dónde sale».
- El esfuerzo ofrece los mismos niveles en ambos clientes (bajo, medio, alto, muy alto,
  máximo): qué niveles acepta cada modelo cambia entre versiones, así que Reins no los
  restringe. Un nivel que Reins no conoce y aparece en un archivo nativo (por ejemplo,
  `minimal` en Codex) se conserva literal como campo propio del cliente.

## Servidores MCP

- Las cabeceras HTTP se editan como filas *Cabecera → Variable* con «Añadir cabecera».
- Los campos de variable sugieren las variables declaradas en el perfil y la política.
- Debajo del formulario, «Así queda» muestra lo que se escribirá en `~/.claude.json` y
  en `~/.codex/config.toml`, generado por el núcleo con las mismas reglas que «Cambios».
