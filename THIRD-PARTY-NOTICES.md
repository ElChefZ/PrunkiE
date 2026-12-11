# Third-party components

PrunkiE uses the libraries below. The full license texts ship with each package (in `Cargo.lock`/the crates.io registry and in each package's `node_modules`).

## Engine and app (Rust)

| Component | Used for | License |
|---|---|---|
| [llama.cpp](https://github.com/ggml-org/llama.cpp) via `llama-cpp-2` / `llama-cpp-sys-2` | built-in local model engine (GGUF, Vulkan) | MIT (llama.cpp); MIT OR Apache-2.0 (bindings) |
| [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) via `diffusion-rs` | local image generator (`prunkie-imagem.exe`) | MIT |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | voice (speech recognition and speech synthesis) | Apache-2.0 |
| [Tauri](https://tauri.app) | window and system bridge | MIT OR Apache-2.0 |
| `reqwest`, `serde`, `serde_json`, `futures-util`, `async-trait`, `thiserror`, `base64`, `sha1`, `sha2`, `encoding_rs` | networking, data, utilities | MIT OR Apache-2.0 (some also BSD/Zlib) |
| `keyring` | API keys in the Windows Credential Manager | MIT OR Apache-2.0 |
| `windows` (windows-rs) | Windows APIs (OCR, PDF, sandbox) | MIT OR Apache-2.0 |
| `pdf-extract`, `calamine`, `zip` | reading PDF, spreadsheets and Word | MIT |

## User interface (npm)

| Component | License |
|---|---|
| `@tauri-apps/api` | MIT OR Apache-2.0 |
| `marked` | MIT |
| `dompurify` | MPL-2.0 OR Apache-2.0 (used under Apache-2.0) |
| `highlight.js` | BSD-3-Clause |
| JetBrains Mono (`@fontsource-variable/jetbrains-mono`) | SIL Open Font License 1.1 |
| IBM Plex Sans (`@fontsource/ibm-plex-sans`) | SIL Open Font License 1.1 |

## Shipped with the installer

| Component | License |
|---|---|
| Vulkan Loader (`vulkan-1.dll`, Khronos / LunarG) | Apache-2.0 |
| NSIS (installer) | zlib/libpng |

AI models (GGUF, Stable Diffusion, voices) are **not** included in the installer. Users download each one, and each model has its own license, shown on its Hugging Face page.
