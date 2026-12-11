# 03 · Capas y precedencia

## Regla

**La capa corporativa prevalece siempre.** La personal añade lo que la corporativa no
define. Cuando ambas definen lo mismo, gana la corporativa y Reins informa de que el
valor personal queda **anulado**, con los dos valores y su origen.

| Tipo | Clave de comparación | Comportamiento |
|---|---|---|
| Valor simple (`instructions`, `orchestrator.*`, `delegation.*`, `providers`) | campo | Gana la corporativa si lo define |
| Subagente, MCP, skill | `name` dentro de su tipo | Gana la entrada corporativa completa; no se mezclan campos |
| Instrucciones | — | Si ambas existen, se concatenan: primero la corporativa, después la personal |
| Reglas del asistente (`assistant.rules`) | `name` | Las corporativas se aplican siempre y no se desactivan; una personal con el mismo `name` se anula; las personales se añaden después |
| Ajustes del asistente (`assistant.agent`, `web`, `check_*`) | campo | Gana la corporativa si lo define y queda bloqueado en el perfil |
| Archivo base de instrucciones | — | Si ambas lo definen, se combinan (primero el corporativo): `CLAUDE.md` importa los dos y `AGENTS.md` se genera con ambos textos |

Las instrucciones se suman en vez de anularse: una norma corporativa no impide que el
usuario añada preferencias propias. El texto corporativo va primero y está marcado.

## Configuración efectiva

Cada elemento de la configuración efectiva conserva su **origen** (`corporate` o
`personal`). La lista de **anulaciones** describe cada valor personal descartado. El CLI
(`reins plan`) y la aplicación muestran ambas cosas.

## Imponer frente a recomendar

En 0.1 Reins escribe solo en la configuración de **usuario**. La precedencia
corporativa se aplica al calcular lo que se escribe, pero el usuario podría editar los
archivos nativos después. Esa edición se detecta como **deriva** (ver `04-validacion.md`).

La imposición real requiere los archivos gestionados del sistema (`managed-settings.json`,
`requirements.toml`), que necesitan permisos de administrador. Reins 0.1 los **lee** y
avisa si existen; generarlos queda para una versión posterior.
