# 25 · Idioma y tamaño de la interfaz

Estado: **implementada** el 2026-12-25.

Pregunta que responde: ¿en qué idioma hablan la app, el CLI y los textos que Reins escribe, y cómo
se ajusta el tamaño de la interfaz?

## 1. Qué se traduce

Español e inglés, en la app, la ayuda y los mensajes del CLI, los errores, los hallazgos del
análisis y las peticiones que Reins hace a los agentes.

No se traduce:

- El contenido de la persona: nombres, instrucciones, skills, subagentes y motivos.
- Los identificadores: comandos, opciones, claves de TOML y JSON, valores de estado, ID de
  problemas y marcas de bloque. Un guion que use `--json` recibe las mismas claves en ambos idiomas.
- Los mensajes que vienen de otro programa (`claude`, `codex`, el sistema).

## 2. Cómo se elige

| Orden | Origen | Para qué |
|---|---|---|
| 1 | `REINS_LANG` (`es`, `en`) | Una ejecución concreta: guiones y pruebas |
| 2 | `language` en `settings.toml` | Lo elegido en Ajustes o con `reins settings set language es\|en\|system` |
| 3 | Idioma del sistema | Español si el sistema está en español; inglés en cualquier otro caso |

**Los textos que se escriben en los archivos de los clientes** siguen los ajustes o el sistema, y
nunca `REINS_LANG`. Si dependieran de la variable, la app y un guion escribirían textos distintos y
cada uno vería como pendiente lo que aplicó el otro. Cambiar el idioma en Ajustes sí puede dejar
cambios por aplicar: son esos textos, y se ven en el plan como cualquier otro.

## 3. Lo guardado en un idioma se entiende en el otro

- La cuarentena guarda el mensaje de cada hallazgo. Al leerla se traduce a partir de la regla.
- La procedencia de una skill y las etiquetas del plan se reconocen en los dos idiomas.
- Una política sin versión se archiva con el ID `unversioned`. Las que ya existían conservan el suyo.

## 4. En la app

Ajustes empieza con **Idioma**, **Tema** y **Tamaño de la interfaz**. Se guardan al elegirlos.

- **Idioma:** «El del sistema», «Español» o «English». Al cambiarlo
  la ventana se recarga. Si hay cambios sin guardar, antes se pregunta.
- **Tamaño de la interfaz:** 80, 90, 100, 110, 125 o 150 %. Afecta a toda la ventana. El zoom del
  lienzo es otra cosa y no cambia.
- El idioma es del equipo. Con una distribución de WSL abierta, Reins le pasa el mismo.
- Con la ventana al mínimo y un tamaño grande, el filtro de clientes baja a una segunda línea y el
  lienzo reserva ese sitio.

## 5. Para quien desarrolla

- Rust: `core/src/i18n.rs`. `pick("es", "en")` para textos fijos, `tr!("es", "en", …)` con
  argumentos y `Text` en constantes. La ayuda del CLI se traduce en `core/src/help.rs`.
- Interfaz: `tr("es", "en")` de `app/src/i18n.ts`. Las dos versiones van juntas en el código, así
  que añadir un texto obliga a escribir ambas.
- El idioma es un estado global del proceso, una excepción a la regla del `AGENTS.md`: pasarlo como
  argumento a cada mensaje y cada error tocaría todas las firmas sin aportar nada, y solo se fija al
  arrancar o al cambiarlo en Ajustes. Las pruebas que lo cambian van en procesos aparte.
- Ninguna lógica compara textos visibles; si es inevitable, reconoce los dos idiomas.

## 6. Criterios de aceptación

1. Con `REINS_LANG=en`, ningún comando del CLI imprime español, ni con éxito ni con error.
2. Toda la ayuda del CLI está traducida.
3. `reins settings set language` se conserva entre ejecuciones y `system` lo quita.
4. `REINS_LANG` no cambia lo que se escribe en los archivos de los clientes.
5. Ninguna pantalla de la app en inglés muestra textos en español, salvo el contenido de la persona.
6. Entre el 80 % y el 150 %, con la ventana mínima, no hay desbordamiento ni controles tapados.
