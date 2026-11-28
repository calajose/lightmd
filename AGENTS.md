# AGENTS.md — LightMD Viewer

Instrucciones permanentes para agentes que trabajen en este repositorio.

---

## Objetivo del proyecto

LightMD Viewer es un visor Markdown ultraligero y multiplataforma construido
en **Rust** con **`egui` / `eframe`** (64 bits, Linux Wayland/X11 y Windows).
La rama clásica en Python + Tkinter compatible con 32 bits se conserva en el
tag `v0.5.0`.

## Filosofía

- **Ligereza y velocidad ante todo.** Arranque casi instantáneo, binario único
  y bajo consumo de RAM.
- **Sin Electron ni navegadores embebidos.** Todo se dibuja en un único
  *surface* nativo de `eframe` (0 sub-ventanas X11 por tabla o bloque).
- **Código claro, modular y testeable.** El parser Markdown y el módulo de
  diagnóstico no dependen de una ventana activa para ejecutarse en tests.

## Estructura del proyecto

```
lightmd/
├── src/
│   ├── main.rs             # entry point de consola y arranque eframe
│   ├── lib.rs              # reexporta módulos y VERSION
│   ├── parser.rs           # parseo Markdown puro y unit tests
│   ├── viewer.rs           # GUI egui/eframe, tablas nativas, búsqueda y atajos
│   ├── theme.rs            # detección de tema del sistema y paletas claro/oscuro
│   └── diagnostics.rs      # log best-effort e informe de diagnóstico
├── resources/
│   ├── lightmd.desktop     # lanzador Freedesktop
│   └── lightmd.png         # icono embebido en el binario
├── scripts/
│   ├── install_linux.sh      # compilador e instalador de usuario en Linux
│   ├── install_windows.ps1   # compilador e instalador de usuario en Windows
│   └── uninstall_linux.sh    # desinstalador
├── Cargo.toml
├── AGENTS.md
├── README.md
├── LICENSE                 # MIT
├── CHANGELOG.md            # cambios por versión (Keep a Changelog + SemVer)
└── .gitignore
```

## Reglas de trabajo para agentes

1. **No hacer commits ni push automáticamente.** Solo cuando el usuario
   lo solicite explícitamente.
2. **No modificar archivos ajenos a la tarea.** Limitarse estrictamente
   a los archivos necesarios para completar la instrucción recibida.
3. **Ejecutar `cargo test` después de cada cambio relevante.** Verificar que
   todo compile sin warnings y siga en verde antes de dar una tarea por
   terminada.

---

Última actualización: 2026-11-28
