# 14 · Mapa del harness, «Probar» y terminal

Pregunta que responde: ¿cómo ve una persona de un vistazo qué recibe cada cliente, y cómo
comprueba que de verdad lo cargó?

## Mapa

> **Sustituido por el lienzo** (`16-lienzo.md`): React Flow se retiró y la estructura se
> dibuja con SVG y HTML propios. «Probar» se mantiene tal como se describe más abajo. La
> terminal integrada de «Trabajar» también se retiró; queda «Abrir en la terminal» en
> «Clientes y avisos». Lo que sigue es el diseño histórico del mapa.

Pantalla «Mapa» (entre Resumen y Perfiles), dibujada con React Flow a partir de la
configuración efectiva:

- **Agente principal** arriba: perfil activo, modelo y esfuerzo por cliente, origen de
  las instrucciones, delegación desactivada si lo está y la política que se aplica.
- **Subagentes** debajo: descripción, modelo y esfuerzo por cliente, origen (corporativo
  o personal) y si se instala en un solo cliente. Los que tienen archivo nativo se leen
  (ver `13-explorador-y-subagentes.md`) para mostrar sus valores reales.
- **Skills de cada subagente** (campo `skills` de sus ajustes propios) colgando de él.
- **Servidores MCP** a la izquierda y **grupos** de skills y hooks a la derecha.
- Filtro «Ambos / Claude Code / Codex».
- Pulsar una pieza abre el editor en la pestaña correspondiente.
- La misma información en forma de lista sigue en «Configuración».

La distribución es fija (filas y columnas), sin motor de diseño automático: el diagrama
es pequeño y así no añade dependencias. React Flow se carga solo al abrir el mapa.

## Probar

`reins verify --agent claude|codex` y el botón «Probar con …» del mapa:

1. Reins arranca el cliente **con su configuración real**, en una carpeta temporal vacía y
   sin permiso para escribir (Claude Code en modo `plan`, Codex con el sandbox
   `read-only`).
2. Le pide que liste, sin usar herramientas, las skills, subagentes y servidores MCP que
   ve en su contexto, en JSON.
3. Compara esa lista con lo que Reins declara para ese cliente (respetando `providers`,
   la delegación y los MCP desactivados). Los nombres se comparan sin espacio de nombres
   de plugin (`plugin:skill`), sin prefijo `mcp__` y sin distinguir `_` de `-`.
4. En Claude Code, los servidores MCP se comprueban además con `claude mcp list`, que
   conecta con cada uno. Su estado manda sobre lo que dice el modelo, porque el modelo
   puede responder antes de que un MCP lento termine de conectar. Un MCP no cargado lleva
   el motivo que da el cliente, por ejemplo una credencial rechazada o un tiempo de espera
   agotado. Si la orden falla, se usa la lista del modelo. Codex no tiene una orden
   equivalente que compruebe la conexión.

Resultados por pieza:

| Resultado | Significado |
|---|---|
| verificado | Reins la declara y el cliente la ve |
| no cargado | Reins la declara, pero el cliente no la ve (falta aplicar, credenciales, error) |
| manual | Skill de invocación manual (`disable-model-invocation: true` o `allow_implicit_invocation: false` en `agents/openai.yaml`): el agente no la lista |
| ajeno | El cliente la ve, pero no la gestiona Reins (plugins, conectores de la cuenta) |

Los resultados se muestran como insignias en el mapa y como resumen debajo. El CLI
termina con código 2 si hay piezas no cargadas.

Límites: es lo que **el agente dice ver**, no una prueba de cada herramienta; usa la
cuenta del usuario y tarda entre 15 s y un par de minutos (arrancar los MCP). El tiempo
máximo es de 240 s y se puede cancelar.

## Abrir en terminal

«Abrir Claude Code/Codex en la terminal» pide una carpeta y abre la terminal del sistema
con el cliente arrancado en ella (Terminal en macOS mediante `osascript`, `cmd` en
Windows, `x-terminal-emulator` en Linux). Reins no controla esa sesión.

## Scripts de hooks

Si el comando de un hook apunta a un archivo existente (`~/bin/check.sh`,
`$HOME/…`), la fila ofrece «Ver script» con el explorador.
