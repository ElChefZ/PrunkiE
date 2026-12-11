<div align="center">

<img src="assets/banner.png" alt="PrunkiE: every model, one conversation" width="100%">

### Chat with Claude, OpenAI, Gemini and local models in one window, and switch models mid-conversation without losing context.

<a href="https://github.com/ElChefZ/PrunkiE/releases/download/v1.13.4/PrunkiE_1.13.4_x64-setup.exe"><img src="https://img.shields.io/badge/Download%20for%20Windows-PrunkiE%201.13.4-2ea44f?style=for-the-badge" alt="Download PrunkiE 1.13.4 for Windows" height="40"></a>

<sub>Free · built with your security first · Windows 10 and 11 (x64) · local models run 100% on your PC</sub>

![Security first](https://img.shields.io/badge/security-first-22c55e) ![Price: free](https://img.shields.io/badge/price-free-brightgreen) ![License: MIT](https://img.shields.io/badge/license-MIT-blue) ![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-16243f) ![Rust + Tauri 2](https://img.shields.io/badge/Rust-Tauri%202-orange)

**🌐 English** · [Português (BR)](README.pt-BR.md) · [Español](README.es.md) · <a href="#security">Security</a> · <a href="../../releases">All versions</a> · <a href="#support-the-project">Support the project</a>

<img src="assets/screenshots/switch-models.png" alt="PrunkiE chat: a local Llama model answers, then the chat continues with Claude after a model switch, marked by a 'now with Claude' divider" width="100%">

<p align="center">
<img src="assets/screenshots/home.png" alt="PrunkiE start screen with the logo and keyboard shortcuts" width="32%">
<img src="assets/screenshots/model-picker.png" alt="Model picker (Ctrl+K) listing Claude, OpenAI, Gemini, the built-in engine and Ollama" width="32%">
<img src="assets/screenshots/local-models.png" alt="Local models panel: built-in engine, TURBO mode, Hugging Face search and suggested downloads" width="32%">
</p>

</div>

---

A desktop app (Tauri 2 + Rust) to chat with many AI models in a single terminal-style window, switching models mid-conversation without losing context.

Claude, OpenAI and Gemini (with your own API key), local models on the built-in engine (llama.cpp with Vulkan) or through Ollama, all in the same chat. It also has an agent mode with sandboxed code, web search, voice, local image generation and projects with files.

<a id="security"></a>

## 🛡️ Built with user security first

AI apps can read your files, run code and open links. That is powerful and risky: a web page or a document can hide instructions that try to make the model leak your data. **PrunkiE was designed around keeping you safe**, and every release goes through a pre-release security audit before it ships.

**Your data stays yours**
- Local models run 100% on your PC and work offline. Conversations, memory and files are stored only on your computer.
- No account, no ads, no telemetry.
- API keys live in the Windows Credential Manager. They are never written to a file and never sent to the app's interface.

**The agent can't run wild**
- Every piece of code the model wants to run shows you the full code first and waits for your OK. There is no "always allow".
- Approved code always runs inside an isolated Windows sandbox (AppContainer + Job Object). It only sees the project folder, has no internet unless you allow it for that one run, and has memory and process limits. There is no unsandboxed fallback.
- The confirmation screen highlights risky code: network access, credentials, or paths outside the project.
- Code never inherits environment variables that look like secrets (`KEY`, `TOKEN`, `SECRET`), and the agent refuses to read key files such as `.env`, `.pem` or `id_rsa`.

**Protection against prompt injection and data leaks**
- Links that did not come from you (for example, from a web page the model read) ask for confirmation before opening, so hidden instructions can't quietly send your data out.
- Text from web pages, files and repositories is treated as data, not as instructions, and can't break out of the app's own markers.
- File names suggested by a model are treated as hostile: no `..`, no absolute paths, and every write stays inside the project folder.
- Web search refuses addresses on your local network. The interface blocks remote images and runs under a strict Content Security Policy.

**Every downloaded model is checked**
- Origin, SHA-256 integrity pinned to the exact repository commit, and weight format (formats that can carry code, like pickle, are blocked).
- The chat template is scanned for hidden instructions and invisible characters, and the file is scanned by Microsoft Defender.

**Safe defaults**
- The local OpenAI-compatible server is off by default, listens only on `127.0.0.1`, always requires a key and refuses requests from web pages.

**Honest limits:** the installer is not code-signed yet (see below), and code you approve can change files inside its project folder. Published audit report (Portuguese): [`docs/auditoria-seguranca-2026-12-09.md`](docs/auditoria-seguranca-2026-12-09.md).

## ⚠️ Disclaimer

PrunkiE is only the interface: a terminal that connects you to AI models. **We do not create, host or distribute any model.** Every LLM you use comes from a third party: cloud providers (Anthropic, OpenAI, Google), Ollama, or files you choose to download from Hugging Face and other sources.

- **Third-party models:** each model is the responsibility of whoever published it, under its own license. The model checks described above reduce risk, but no check can guarantee that a downloaded file is free of malicious code. Only download models from sources you trust.
- **How you use it:** you are responsible for how you use the app and the models, and for the code you approve in agent mode. The developer is not responsible for misuse of the app or for any damage caused by third-party models.
- PrunkiE is provided "as is", without warranty of any kind, as stated in the [MIT License](LICENSE).
## Download

The Windows 10/11 (x64) installer is on the repository's **Releases** page.

> **The installer is not digitally signed.** The first time, Windows SmartScreen may show "Windows protected your PC". To continue, click **More info → Run anyway**. If you'd rather not trust the binary, build it yourself from this source (see below).

## Features

- **One conversation, many models.** Switching models writes a `.md` handoff summary so the next model picks up where the last one stopped. A shared memory file is sent to every model.
- **Built-in local engine.** Runs `.gguf` models inside the app with automatic GPU offload through Vulkan (NVIDIA, AMD, Intel). Search Hugging Face, see which files fit your GPU, download with resume and SHA-256 check.
- **Model security check.** Every downloaded model is checked: origin, SHA-256 integrity, weight format (no pickle), suspicious text in the chat template, and a Microsoft Defender scan.
- **TURBO mode** keeps the model loaded and the GPU warm; **compact mode** asks every model for short, direct answers.
- **Vision** with local vision models (mmproj) and cloud models; attach images by button, paste or drag.
- **Attachments and projects:** text, code, PDF (with Windows OCR for scanned PDFs), Word, PowerPoint and spreadsheets. Projects keep files and notes across conversations.
- **Skills:** reusable instructions in `.md` files, called with `/name` in the chat.
- **Web search** and deep research with numbered sources (public sites only).
- **Agent mode:** read/write files in the project folder and run PowerShell, Python or JavaScript, with a confirmation every time.
- **Code blocks saved automatically** as files in the conversation's project, with the previous version kept.
- **Voice:** hands-free voice chat fully on your PC (Whisper small + Supertonic 3 via sherpa-onnx), Portuguese, English and Spanish.
- **Local image generation** with Stable Diffusion 1.5 (stable-diffusion.cpp, Vulkan).
- **Local OpenAI-compatible server** (off by default, 127.0.0.1 only, always requires a key).
- UI in English, Portuguese and Spanish (follows the Windows language).

## Build

Requirements:
- Windows 10/11 x64;
- Node.js 20+;
- Rust (stable, MSVC);
- Visual Studio 2022 Build Tools (C++);
- [Vulkan SDK](https://vulkan.lunarg.com/);
- LLVM/Clang (for llama.cpp's `bindgen`).

Tool paths are set in `src-tauri/.cargo/config.toml`; adjust them for your machine.

```powershell
npm install
npm run tauri dev      # development
npm run tauri build    # installer in <target-dir>/release/bundle/nsis
```

Files that are not in the repository and must be placed in `src-tauri/resources/` before `tauri build`:
- `vulkan-1.dll`: the Vulkan loader, shipped with the Vulkan SDK (`Bin` or `Runtime`).
- `prunkie-imagem.exe`: the image generator. Build `src-tauri/imagem` inside the Visual Studio environment, with Ninja on the PATH and `_CL_=/MT`, using `cargo build --release`.

UI-only preview in the browser with demo data: `npm run dev` and open http://localhost:1420 (`src/devmock.ts` mocks the backend).

Tests: `cargo test` in `src-tauri`. End-to-end engine test (downloads a 400 MB model): `cargo test engine_live -- --ignored --nocapture`.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+K | model picker and commands |
| Ctrl+N | new chat |
| Ctrl+H / Ctrl+E | history / export .md |
| Ctrl+P | presets |
| Ctrl+F | smart search |
| Ctrl+L | local models |
| Ctrl+J | skills |
| Ctrl+O | my files |
| Ctrl+. | settings |
| Ctrl+, | API keys |
| Esc | stop the reply / close panel |
| Enter / Shift+Enter | send / new line |

## Project structure

```
src/                      frontend (Vite + TypeScript, no framework)
src-tauri/src/
  lib.rs                  Tauri setup and command registration
  commands.rs             IPC commands (streaming via Channel)
  keystore.rs             API keys in the Windows Credential Manager
  providers/              Claude, OpenAI, Gemini, Ollama and the built-in engine
  native/                 built-in llama.cpp engine, GGUF reader, downloads
  security.rs             model security check
  agent.rs                agent mode tools and sandbox
  files.rs, projects.rs   attachments and projects
  web.rs, server.rs       web search and local OpenAI-compatible server
src-tauri/imagem/         separate image generator (stable-diffusion.cpp)
```

Detailed development notes (in Portuguese) are in [README.pt-BR.md](README.pt-BR.md).

## Support the project

PrunkiE is free and open source. If it saves you time, a donation helps keep development going. Thank you! 💛

👉 **[Donation options (crypto wallets)](https://github.com/ElChefZ/ElChefZ/blob/main/SUPPORT.md)**

A ⭐ on this repo helps too.

**More free tools by the same developer:** [MiniWin](https://github.com/ElChefZ/MiniWin), tiling windows for Windows · [PassSecure](https://github.com/ElChefZ/PassSecure), password-locked folders · [CleanPano](https://github.com/CleanPano/CleanPano), a PC cleaner · [CleanWinVista](https://github.com/CleanPano/CleanWinVista), a dock for Windows

## License

[MIT](LICENSE). Third-party libraries and their licenses: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
