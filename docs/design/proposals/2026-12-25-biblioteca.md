# Propuesta · Biblioteca por pestañas y respuesta al pulsar

> Aprobada por el usuario e implementada el 2026-12-25; el cambio está publicado en `DESIGN.md`.

## Evidencia

Revisión de la interfaz del 2026-12-25 en el WebKit del sistema (claro 1440 × 900, oscuro
860 × 600), con los criterios de `unslop-anything` y `emil-design-eng` leídos como referencia, sin
instalarlos. Lo que incumplía `DESIGN.md` ya está corregido; aquí queda lo que cambia la estructura
o el contrato.

En «Biblioteca» el contenido mide 2.255 px dentro de una hoja de 713 px. El formulario de importar
ocupa toda la primera pantalla y lo que espera una decisión, la cuarentena, queda debajo.

## Qué se propone

1. **Biblioteca en tres pestañas** con el componente `Tabs` existente: «Cuarentena · 2»,
   «Aprobadas» e «Importar». Se abre en Cuarentena si hay algo pendiente; si no, en Aprobadas.
   Tras importar, si algo queda retenido, pasa a Cuarentena.
2. **Fila de cuarentena más corta.** A la vista: nombre, origen, hallazgos y la decisión. «Revisar o
   limpiar con un agente» pasa a un desplegable cerrado.
3. **Opciones de importar plegadas.** A la vista: origen, dirección, perfil y «Ver qué trae». El
   resto (nombre nuevo, reemplazar, solo skills, política corporativa), en «Más opciones», abierto si
   alguna está activa.
4. **Respuesta al pulsar.** Los botones bajan a escala 0,97 durante 120 ms, sin cambio con
   movimiento reducido. `DESIGN.md` no lo contempla hoy.
5. **Hojas sin animación de salida.** El contrato pide 180 ms, pero no está implementada. Son
   pantallas de uso frecuente y se cierran con `Esc`: se propone quitarla del contrato.

No se quita ninguna función ni cambian colores, tipografía, componentes o navegación principal.

## Descartado

`gsap`, `reanimate`, `mobile-app-ui-design` y `hallmark` (webs nuevas, animación de scroll y
móvil), y `ui-ux-pro-max`, `frontend-design` y `unslop` para elegir una estética: Reins ya tiene una
aprobada.

## Cambio en `DESIGN.md` si se aprueba

- «Movimiento»: añadir la fila «Botón al pulsar» y quitar la salida de «Hojas».
- «Estructura compartida»: `Tabs` también en Biblioteca.
- «Decisiones aplazadas»: `distill` de Biblioteca, hecho; Editor y Perfiles siguen aplazados.
