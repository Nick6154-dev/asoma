# Cómo participar

*English below.*

## Avisar de un error

Abre una incidencia con la versión de Windows, el dispositivo, su versión de iOS o iPadOS y los pasos para repetirlo. El registro está en `%APPDATA%\Asoma\asoma.log`; bórrale las direcciones IP si no quieres publicarlas.

## Proponer un cambio

Para algo grande, abre antes una incidencia. Necesitas Windows, Rust estable, las herramientas de C++ de Visual Studio y Node.js 22. Antes de enviar el cambio:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
node tools/check_sharing.mjs target/release/asoma.exe
```

La última prueba abre el programa y comparte un dibujo con Chrome o Edge. No captura tu pantalla. Cierra Asoma antes de ejecutarla.

- **Memoria primero.** No añadas dependencias ni procesos sin medir lo que ocupan.
- **`unsafe`** solo se permite en `mirror-platform`, y cada bloque explica por qué es correcto.
- **Sin `unwrap` ni `expect`** fuera de las pruebas.
- **Textos** en español y en inglés: `crates/mirror-desktop/ui/text.js` y `crates/mirror-web/page/text.js`.
- **Commits** con el formato de [Conventional Commits](https://www.conventionalcommits.org/es/).
- **No se aceptan** cambios para saltarse protecciones de contenido (DRM), ni código sin licencia compatible con la GPL-3.0.

Al contribuir aceptas que tu cambio se publique con la licencia GPL-3.0. Conservas tus derechos de autor.

---

# Contributing

**Bugs:** open an issue with your Windows version, the device, its iOS or iPadOS version and the steps to repeat it. The log is in `%APPDATA%\Asoma\asoma.log`; remove IP addresses if you prefer not to publish them.

**Changes:** for anything large, open an issue first. Run the commands above before you send it. The last one opens the program and shares a drawing with Chrome or Edge; it never captures your screen. Close Asoma first.

- **Memory first.** Do not add dependencies or processes without measuring them.
- **`unsafe`** is only allowed in `mirror-platform`, and every block explains why it is sound.
- **No `unwrap` or `expect`** outside tests.
- **Texts** in Spanish and English, in both `text.js` files.
- **Commits** follow [Conventional Commits](https://www.conventionalcommits.org/).
- **Not accepted:** ways around content protection (DRM), or code whose licence is not compatible with GPL-3.0.

By contributing you agree to publish your change under GPL-3.0. You keep your copyright.
