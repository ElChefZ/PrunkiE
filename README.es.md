<div align="center">

<img src="assets/banner.png" alt="PrunkiE: todos los modelos, una conversación" width="100%">

### Chatea con Claude, OpenAI, Gemini y modelos locales en una sola ventana, y cambia de modelo en mitad de la conversación sin perder el contexto.

<a href="https://github.com/ElChefZ/PrunkiE/releases/download/v1.13.4/PrunkiE_1.13.4_x64-setup.exe"><img src="https://img.shields.io/badge/Descargar%20para%20Windows-PrunkiE%201.13.4-2ea44f?style=for-the-badge" alt="Descargar PrunkiE 1.13.4 para Windows" height="40"></a>

<sub>Gratis · hecho con tu seguridad primero · Windows 10 y 11 (x64) · los modelos locales funcionan 100% en tu PC</sub>

![Security first](https://img.shields.io/badge/security-first-22c55e) ![Precio: gratis](https://img.shields.io/badge/precio-gratis-brightgreen) ![License: MIT](https://img.shields.io/badge/license-MIT-blue) ![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-16243f) ![Rust + Tauri 2](https://img.shields.io/badge/Rust-Tauri%202-orange)

[English](README.md) · [Português (BR)](README.pt-BR.md) · **🌐 Español** · <a href="#seguridad">Seguridad</a> · <a href="../../releases">Todas las versiones</a> · <a href="#apoya-el-proyecto">Apoya el proyecto</a>

<img src="assets/screenshots/switch-models.png" alt="Chat de PrunkiE: un modelo Llama local responde y la conversación sigue con Claude tras cambiar de modelo" width="100%">

<p align="center">
<img src="assets/screenshots/home.png" alt="Pantalla de inicio de PrunkiE con el logo y los atajos de teclado" width="32%">
<img src="assets/screenshots/model-picker.png" alt="Selector de modelos (Ctrl+K) con Claude, OpenAI, Gemini, el motor integrado y Ollama" width="32%">
<img src="assets/screenshots/local-models.png" alt="Panel de modelos locales: motor integrado, modo TURBO, búsqueda en Hugging Face y descargas sugeridas" width="32%">
</p>

<sub>Capturas en inglés: la aplicación también está en español y sigue el idioma de Windows.</sub>

</div>

---

Una aplicación de escritorio (Tauri 2 + Rust) para chatear con muchos modelos de IA en una sola ventana estilo terminal, cambiando de modelo en mitad de la conversación sin perder el contexto.

Claude, OpenAI y Gemini (con tu propia clave de API), modelos locales en el motor integrado (llama.cpp con Vulkan) o a través de Ollama, todo en el mismo chat. También tiene modo agente con código aislado, búsqueda web, voz, generación de imágenes local y proyectos con archivos.

<a id="seguridad"></a>

## 🛡️ Hecho con la seguridad del usuario primero

Las aplicaciones de IA pueden leer tus archivos, ejecutar código y abrir enlaces. Eso es potente y arriesgado: una página web o un documento puede esconder instrucciones para que el modelo filtre tus datos. **PrunkiE fue diseñado para protegerte**, y cada versión pasa por una auditoría de seguridad antes de publicarse.

**Tus datos siguen siendo tuyos**
- Los modelos locales funcionan 100% en tu PC y sin internet. Conversaciones, memoria y archivos se guardan solo en tu ordenador.
- Sin cuenta, sin anuncios, sin telemetría.
- Las claves de API se guardan en el Administrador de credenciales de Windows. Nunca se escriben en un archivo ni se envían a la interfaz.

**El agente no actúa por su cuenta**
- Todo código que el modelo quiere ejecutar te muestra el código completo y espera tu OK. No existe "permitir siempre".
- El código aprobado siempre se ejecuta en una zona aislada de Windows (AppContainer + Job Object). Solo ve la carpeta del proyecto, no tiene internet salvo que lo permitas para esa ejecución y tiene límites de memoria y de procesos. No hay alternativa sin aislamiento.
- La pantalla de confirmación resalta el código arriesgado: acceso a la red, credenciales o rutas fuera del proyecto.
- El código nunca hereda variables de entorno con aspecto de secreto (`KEY`, `TOKEN`, `SECRET`), y el agente se niega a leer archivos de claves como `.env`, `.pem` o `id_rsa`.

**Protección contra instrucciones ocultas y fugas de datos**
- Los enlaces que no vienen de ti (por ejemplo, de una página que leyó el modelo) piden confirmación antes de abrirse, para que unas instrucciones ocultas no puedan sacar tus datos en silencio.
- El texto de páginas web, archivos y repositorios se trata como datos, no como órdenes, y no puede salirse de las marcas propias de la aplicación.
- Los nombres de archivo que sugiere un modelo se tratan como hostiles: sin `..`, sin rutas absolutas, y todo se escribe dentro de la carpeta del proyecto.
- La búsqueda web rechaza direcciones de tu red local. La interfaz bloquea imágenes remotas y funciona con una Content Security Policy estricta.

**Cada modelo descargado se revisa**
- Origen, integridad SHA-256 ligada al commit exacto del repositorio y formato de los pesos (se bloquean formatos que pueden llevar código, como pickle).
- La plantilla del chat se revisa en busca de instrucciones ocultas y caracteres invisibles, y el archivo pasa por Microsoft Defender.

**Valores seguros por defecto**
- El servidor local compatible con OpenAI viene apagado, solo escucha en `127.0.0.1`, siempre exige una clave y rechaza peticiones de páginas web.

**Límites, sin esconderlos:** el instalador todavía no tiene firma digital (ver abajo) y el código que apruebas puede modificar archivos dentro de la carpeta de su proyecto. Informe de auditoría publicado (en portugués): [`docs/auditoria-seguranca-2026-12-09.md`](docs/auditoria-seguranca-2026-12-09.md).

## ⚠️ Aviso de responsabilidad

PrunkiE es solo la interfaz: una terminal que te conecta con modelos de IA. **No creamos, alojamos ni distribuimos ningún modelo.** Todo LLM que usas viene de terceros: proveedores en la nube (Anthropic, OpenAI, Google), Ollama, o archivos que eliges descargar de Hugging Face y otras fuentes.

- **Modelos de terceros:** cada modelo es responsabilidad de quien lo publicó, bajo su propia licencia. Las revisiones de modelos descritas arriba reducen el riesgo, pero ninguna revisión garantiza que un archivo descargado esté libre de código malicioso. Descarga modelos solo de fuentes en las que confíes.
- **Uso de la aplicación:** eres responsable de cómo usas la aplicación y los modelos, y del código que apruebas en el modo agente. El desarrollador no se hace responsable del uso de la aplicación para otros fines ni de daños causados por modelos de terceros.
- PrunkiE se ofrece "tal cual", sin garantía de ningún tipo, como indica la [licencia MIT](LICENSE).
## Descargar

El instalador para Windows 10/11 (x64) está en la página **Releases** del repositorio.

> **El instalador no tiene firma digital.** La primera vez, Windows SmartScreen puede mostrar "Windows protegió su PC". Para continuar, haz clic en **Más información → Ejecutar de todas formas**. Si prefieres no confiar en el binario, compílalo tú mismo desde este código (ver abajo).

## Funciones

- **Una conversación, muchos modelos.** Al cambiar de modelo se escribe un resumen `.md` para que el siguiente modelo siga donde lo dejó el anterior. Un archivo de memoria compartida se envía a todos los modelos.
- **Motor local integrado.** Ejecuta modelos `.gguf` dentro de la aplicación con GPU automática por Vulkan (NVIDIA, AMD, Intel). Busca en Hugging Face, mira qué archivos caben en tu tarjeta gráfica y descarga con reanudación y comprobación SHA-256.
- **Revisión de seguridad de modelos.** Origen, integridad SHA-256, formato de los pesos (sin pickle), texto sospechoso en la plantilla y análisis con Microsoft Defender.
- **Modo TURBO** mantiene el modelo cargado y la GPU lista; el **modo compacto** pide a todos los modelos respuestas cortas y directas.
- **Visión** con modelos locales de visión (mmproj) y modelos en la nube; adjunta imágenes con el botón, pegando o arrastrando.
- **Adjuntos y proyectos:** texto, código, PDF (con el OCR de Windows para PDF escaneados), Word, PowerPoint y hojas de cálculo. Los proyectos conservan archivos y notas entre conversaciones.
- **Skills:** instrucciones reutilizables en archivos `.md`, que se llaman con `/nombre` en el chat.
- **Búsqueda web** e investigación a fondo con fuentes numeradas (solo sitios públicos).
- **Modo agente:** leer y escribir archivos en la carpeta del proyecto y ejecutar PowerShell, Python o JavaScript, con confirmación cada vez.
- **Bloques de código guardados solos** como archivos en el proyecto de la conversación, conservando la versión anterior.
- **Voz:** conversación por voz manos libres, toda en tu PC (Whisper small + Supertonic 3 vía sherpa-onnx), en portugués, inglés y español.
- **Generación de imágenes local** con Stable Diffusion 1.5 (stable-diffusion.cpp, Vulkan).
- **Servidor local compatible con OpenAI** (apagado por defecto, solo 127.0.0.1, siempre exige clave).
- Interfaz en inglés, portugués y español (sigue el idioma de Windows).

## Compilar

Requisitos:
- Windows 10/11 x64;
- Node.js 20+;
- Rust (stable, MSVC);
- Visual Studio 2022 Build Tools (C++);
- [Vulkan SDK](https://vulkan.lunarg.com/);
- LLVM/Clang (para el `bindgen` de llama.cpp).

Las rutas de estas herramientas están en `src-tauri/.cargo/config.toml`; ajústalas a tu máquina.

```powershell
npm install
npm run tauri dev      # desarrollo
npm run tauri build    # instalador en <target-dir>/release/bundle/nsis
```

Archivos que no están en el repositorio y deben ir en `src-tauri/resources/` antes de `tauri build`:
- `vulkan-1.dll`: el cargador de Vulkan, incluido en el Vulkan SDK (`Bin` o `Runtime`).
- `prunkie-imagem.exe`: el generador de imágenes. Compila `src-tauri/imagem` dentro del entorno de Visual Studio, con Ninja en el PATH y `_CL_=/MT`, usando `cargo build --release`.

Vista previa solo de la interfaz en el navegador, con datos de demostración: `npm run dev` y abre http://localhost:1420 (`src/devmock.ts` simula el backend).

Pruebas: `cargo test` en `src-tauri`. Prueba completa del motor (descarga un modelo de 400 MB): `cargo test engine_live -- --ignored --nocapture`.

## Atajos de teclado

| Atajo | Acción |
|---|---|
| Ctrl+K | selector de modelos y comandos |
| Ctrl+N | nueva conversación |
| Ctrl+H / Ctrl+E | historial / exportar .md |
| Ctrl+P | presets |
| Ctrl+F | búsqueda inteligente |
| Ctrl+L | modelos locales |
| Ctrl+J | skills |
| Ctrl+O | mis archivos |
| Ctrl+. | ajustes |
| Ctrl+, | claves de API |
| Esc | detener la respuesta / cerrar panel |
| Enter / Shift+Enter | enviar / nueva línea |

Las notas de desarrollo detalladas (en portugués) están en [README.pt-BR.md](README.pt-BR.md).

<a id="apoya-el-proyecto"></a>

## Apoya el proyecto

PrunkiE es gratis y de código abierto. Si te ahorra tiempo, una donación ayuda a mantener el desarrollo. ¡Gracias! 💛

👉 **[Opciones de donación (billeteras cripto)](https://github.com/ElChefZ/ElChefZ/blob/main/SUPPORT.md)**

Una ⭐ en este repositorio también ayuda.

**Más herramientas gratis del mismo desarrollador:** [MiniWin](https://github.com/ElChefZ/MiniWin), ventanas en mosaico para Windows · [PassSecure](https://github.com/ElChefZ/PassSecure), carpetas con contraseña · [CleanPano](https://github.com/CleanPano/CleanPano), limpiador de PC · [CleanWinVista](https://github.com/CleanPano/CleanWinVista), un dock para Windows

## Licencia

[MIT](LICENSE). Bibliotecas de terceros y sus licencias: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
