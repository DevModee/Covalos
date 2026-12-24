# Covalos Desktop 1.3.1

Tauri 2, Rust, React, CodeMirror y SQLite. La carpeta `desktop/` tiene su propio proyecto de Cargo. Los comandos de la raíz de Covalos compilan el IDE anterior.

## Preparar la interfaz

Usá Node.js con npm, Rust estable y los [requisitos de Tauri para tu sistema](https://v2.tauri.app/start/prerequisites/). Desde `desktop/`, ejecutá en orden los siguientes comandos. El ejecutable incluye el contenido de `dist/`.

```sh
npm ci
npm run lint
npm run build
node --test tests/assist.test.mjs tests/marketplace.test.mjs tests/workspace/workspace.test.mjs
```

## Compilar el host

En Windows con MSVC, el script de PowerShell prepara el compilador y el SDK.

```powershell
npm run cargo -- test --locked --features qa
npm run cargo -- clippy --locked --all-targets --features qa -- -D warnings
npm run cargo -- build --release --locked --features hosted-production
```

En Linux y macOS, Tauri necesita un ícono PNG con canal alfa en `src-tauri/icons/icon.png`. Usá el PNG de 256 píxeles incluido en el ícono del proyecto.

```sh
cd src-tauri
cp ../../assets/brand/covalos-desktop.png icons/icon.png
cargo test --locked --features qa
cargo build --release --locked --features hosted-production
```

La compilación de producción usa datos propios. Para pruebas de interfaz sin cuentas se puede usar `node tests/ui.mjs approvals attention assist` desde `desktop/`. La prueba nativa abre una ventana real y requiere una compilación separada con `--features qa`.

`node tests/ui.mjs live` corre una sola prueba. `tests/native.mjs` abre la ventana sin tomar el teclado; `COVALOS_QA_X` y `COVALOS_QA_Y` eligen la pantalla, y `CARGO_TARGET_DIR` la carpeta de compilación. Con `--turn` ejecuta además una tarea real de Claude Code, que usa la cuenta conectada.

## Guías

- [Conversaciones, permisos, contexto y verificación](integration/1.3.1.md)
- [Conectores y protocolos](integration/PROTOCOLOS.md)
- [Marketplace y paquetes locales](integration/marketplace/README.md)
- [Paquetes por plataforma](../docs/RELEASE.md)
