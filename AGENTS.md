# Contrato de desarrollo de Reins

Este archivo rige el desarrollo de este repositorio. No sustituye las instrucciones
globales del usuario.

## Idioma

- Documentación, comentarios, rustdoc, planes y textos de commits/PR en español.
- Código, identificadores, claves de esquemas, comandos y errores literales en inglés.

## Principios

1. **Simplicidad primero.** Implementa la solución más pequeña que cumpla el requisito.
   No añadas traits, genéricos, capas ni crates hasta que existan dos casos reales que
   los necesiten.
2. **La especificación precede al código.** Los cambios de comportamiento se reflejan
   antes en `docs/spec/`.
3. **Reglas en el dominio, no en la interfaz.** La UI y el CLI usan el mismo núcleo; la
   UI nunca escribe configuración por su cuenta.
4. **Vista previa antes de escribir.** Toda escritura en configuración de un cliente
   muestra antes el cambio y conserva un respaldo recuperable.
5. **Honestidad de estados.** Distingue declarado, instalado y verificado. Una
   validación estática no acredita que un cliente haya cargado algo.

## Rust

El usuario está aprendiendo Rust: el código debe poder leerse y aprenderse.
Se aplican los estándares corporativos de desarrollo (calidad, documentación,
estructura, errores, patrones y cadena de suministro) adaptados a Rust:

- **Módulos** con una sola responsabilidad y dependencias explícitas; sin estado global
  mutable ni clientes globales.
- **Datos externos** (archivos de configuración, salida de procesos) se deserializan con
  `serde` y se validan explícitamente; los tipos no sustituyen esa validación.
- **Errores** con `Result` y tipos de error con significado. Prohibidos `unwrap()` y
  `expect()` fuera de las pruebas, salvo un comentario que justifique por qué no puede
  fallar.
- **Recursos** liberados mediante RAII; `async` solo donde aporte algo real.
- **Documentación** con `//!` en cada módulo y `///` en todo elemento público: propósito
  y, cuando no sea evidente, errores, efectos e invariantes. No repitas la firma.
- **Dependencias** mínimas, justificadas y auditadas.

### Comprobaciones obligatorias

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo llvm-cov --workspace --fail-under-lines 95
```

La cobertura de líneas de todo el Rust (núcleo, CLI y comandos de la app) no baja del 95 %.
Las pruebas comprueban comportamiento con aserciones reales, usan directorios temporales y
nunca lanzan los `claude` o `codex` reales (agentes falsos vía `Paths.search_path`).

El lint `missing_docs` debe estar activo en las crates públicas. La auditoría de
dependencias (`cargo audit` o `cargo deny`) se añade cuando exista el primer `Cargo.lock`.

## Frontend

React + TypeScript dentro de Tauri, siguiendo las convenciones de NearProd. Reutiliza
componentes antes de crear otros nuevos; las decisiones visuales importantes se proponen
antes de implementarse.
