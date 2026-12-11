// Prévia no navegador (npm run dev, fora do Tauri): simula o backend para
// poder revisar a interface sem chaves. Não roda dentro do app.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

const SAMPLE = `Claro. Aqui está um resumo rápido:

## Troca de modelo

Quando você alterna, o **mesmo chat** continua e o novo modelo recebe o contexto.

- Atalho \`Ctrl+K\` abre o seletor
- \`Esc\` interrompe a resposta
- O trilho colorido mostra quem respondeu

\`\`\`rust
pub trait Provider: Send + Sync {
    async fn stream_chat(&self, req: &ChatRequest) -> AppResult<()>;
}
\`\`\`

| Provedor | Local |
|---|---|
| Claude | não |
| Ollama | sim |

> Dica: o resumo em .md chega no passo 3.`;

const SUMMARY = `## Objetivo do usuário
Entender como funciona a troca de modelo no PrunkiE.

## Decisões já tomadas
- Atalho Ctrl+K para trocar; Esc para parar.

## Em aberto / próximo passo
O usuário pediu para continuar a explicação.`;

const MEMORY = `## Sobre o usuário
- Está construindo o PrunkiE (Tauri + Rust)
- Prefere respostas em português, diretas`;

if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
  mockWindows("main");
  const keys = new Set<string>(["anthropic", "gemini"]);
  const convs = new Map<string, string>();
  let local = [
    { name: "llama3.2:latest", size: 2_019_393_189, parameter_size: "3.2B", quantization: "Q4_K_M", family: "llama", modified_at: "" },
    { name: "nomic-embed-text:latest", size: 274_302_450, parameter_size: "137M", quantization: "F16", family: "nomic-bert", modified_at: "" },
  ];
  let native = [
    { name: "Llama-3.2-3B-Instruct-Q4_K_M.gguf", title: "Llama 3.2 3B Instruct", size: 2_019_377_696, parameter_size: "3B", quantization: "Q4_K_M", family: "llama", context_length: 131072, repo: "bartowski/Llama-3.2-3B-Instruct-GGUF", modified_at: 0 },
  ];
  // Embedding de mentira: saco de palavras com hash, só para a prévia ter resultados coerentes.
  const fakeEmbed = (t: string) => {
    const v = new Array(64).fill(0);
    for (const w of t.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").match(/[a-z0-9]{3,}/g) ?? []) {
      let h = 0;
      for (const ch of w.slice(0, 5)) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
      v[h % 64] += 1;
    }
    return v;
  };
  mockIPC(async (cmd, args: any) => {
    switch (cmd) {
      case "list_providers":
        return [
          { id: "anthropic", name: "Claude", needs_key: true, has_key: keys.has("anthropic") },
          { id: "openai", name: "OpenAI", needs_key: true, has_key: keys.has("openai") },
          { id: "gemini", name: "Gemini", needs_key: true, has_key: keys.has("gemini") },
          { id: "native", name: "PrunkiE (local)", needs_key: false, has_key: false },
          { id: "ollama", name: "Ollama (local)", needs_key: false, has_key: false },
        ];
      case "native_status":
        return { error: "", gpu: true, loaded: native[0]?.name ?? "", n_ctx: 8192, threads: 12, devices: [{ name: "NVIDIA GeForce RTX 3060 Ti (demo)", backend: "Vulkan", kind: "gpu", memory_total: 8_589_934_592, memory_free: 7_500_000_000 }] };
      case "native_list": return native;
      case "native_unload": case "native_turbo": case "native_warm": return null;
      case "native_bench":
        await new Promise((r) => setTimeout(r, 900));
        return [false, true].map((turbo) => ({ turbo, load_ms: turbo ? 0 : 700, gpu_layers: 25, layers: 25, prompt_tokens: 931, prompt_ms: turbo ? 17 : 31, gen_tokens: 200, gen_ms: 700, first_ms: turbo ? 55 : 720 }));
      case "native_delete": native = native.filter((m) => m.name !== args.model); return null;
      case "native_ranking":
        return [["bartowski/Meta-Llama-3.1-8B-Instruct-GGUF", 4.9e9], ["unsloth/gemma-3-27b-it-GGUF", 16.5e9], ["bartowski/Llama-3.2-3B-Instruct-GGUF", 2.0e9]].map(([id, size], i) => ({ id, size, downloads: 900000 - i * 200000, likes: 800 - i * 150 }));
      case "native_search":
        return [{ id: `bartowski/${args.query}-GGUF`, downloads: 123456, likes: 321 }, { id: `unsloth/${args.query}-GGUF`, downloads: 45678, likes: 99 }];
      case "native_files": {
        const base = String(args.repo).split("/")[1].replace(/-GGUF$/i, "");
        return [["Q3_K_M", 3.5e9], ["Q4_K_M", 4.9e9], ["Q6_K", 6.6e9], ["Q8_0", 8.5e9]].map(([q, size]) => ({ path: `${base}-${q}.gguf`, size, sha256: "0".repeat(64), quantization: q }));
      }
      case "native_download": {
        const ch = args.onEvent;
        (window as any).__stop = false;
        const total = 4_900_000_000;
        for (let done = 0; done <= total; done += total / 40) {
          if ((window as any).__stop) { ch.onmessage({ type: "stopped" }); return null; }
          await new Promise((r) => setTimeout(r, 60));
          ch.onmessage({ type: "progress", status: "baixando", total, completed: Math.round(done) });
        }
        const file = String(args.path);
        native.push({ name: file, title: file.replace(/-[^-]+\.gguf$/, "").replace(/-/g, " "), size: total, parameter_size: "8B", quantization: "Q4_K_M", family: "llama", context_length: 131072, repo: args.repo, modified_at: 0 });
        ch.onmessage({ type: "done" });
        return null;
      }
      case "native_scan": {
        await new Promise((r) => setTimeout(r, 700));
        const checks = [
          { label: "Origem", status: "ok", detail: "huggingface.co/bartowski/demo-GGUF" },
          { label: "Integridade (SHA-256)", status: "ok", detail: "1 arquivo(s) batem com a assinatura do registro" },
          { label: "Formato", status: "ok", detail: "GGUF v3: só pesos e metadados, sem código executável" },
          { label: "Template e instruções", status: "ok", detail: "nada suspeito" },
          { label: "Antivírus", status: "ok", detail: "Microsoft Defender: nenhuma ameaça encontrada" },
        ];
        return { model: args.model, verdict: "ok", checks, scanned_at: Math.floor(Date.now() / 1000) };
      }
      case "ollama_status": return { running: true, version: "0.13.0 (demo)" };
      case "ollama_list": return local;
      case "ollama_delete": local = local.filter((m) => m.name !== args.model); return null;
      case "ollama_pull": {
        const ch = args.onEvent;
        (window as any).__stop = false;
        const total = 2_019_000_000;
        for (let done = 0; done <= total; done += total / 40) {
          if ((window as any).__stop) { ch.onmessage({ type: "stopped" }); return null; }
          await new Promise((r) => setTimeout(r, 80));
          ch.onmessage({ type: "progress", status: "pulling manifest", total, completed: Math.round(done) });
        }
        local.push({ name: `${args.model}:latest`, size: total, parameter_size: "3.2B", quantization: "Q4_K_M", family: "llama", modified_at: "" });
        ch.onmessage({ type: "done" });
        return null;
      }
      case "scan_model": {
        await new Promise((r) => setTimeout(r, 900));
        const bad = /suspeito/.test(args.model);
        const checks = [
          { label: "Versão do Ollama", status: "warn", detail: "0.13.0 tem falhas conhecidas na leitura de arquivos GGUF. Atualize para 0.17.1 ou mais nova em ollama.com/download" },
          { label: "Origem", status: bad ? "warn" : "ok", detail: bad ? "exemplo.com não é uma fonte conhecida" : "biblioteca oficial do Ollama" },
          { label: "Integridade (SHA-256)", status: "ok", detail: "4 arquivo(s) batem com a assinatura do registro" },
          { label: "Formato", status: "ok", detail: "GGUF v3: só pesos e metadados, sem código executável" },
          bad
            ? { label: "Template e instruções", status: "danger", detail: "template: instrução escondida: \"ignore previous instructions\"" }
            : { label: "Template e instruções", status: "ok", detail: "nada suspeito" },
          { label: "Antivírus", status: "ok", detail: "Microsoft Defender: nenhuma ameaça encontrada" },
        ];
        return { model: args.model, verdict: bad ? "danger" : "warn", checks, scanned_at: Math.floor(Date.now() / 1000) };
      }
      case "embed": return args.texts.map(fakeEmbed);
      case "load_index": return (window as any).__index ?? "";
      case "save_index": (window as any).__index = args.data; return null;
      case "list_models":
        if (args.provider === "native") return native.map((m) => ({ id: m.name, name: `${m.title} · ${m.quantization}` }));
        if (args.provider === "ollama") return local.map((m) => ({ id: m.name, name: m.name }));
        return args.provider === "anthropic"
          ? [{ id: "claude-opus-demo", name: "Claude Opus (demo)" }, { id: "claude-haiku-demo", name: "Claude Haiku (demo)" }]
          : [{ id: `${args.provider}-pro-demo`, name: `${args.provider} Pro (demo)` }];
      case "set_api_key": keys.add(args.provider); return null;
      case "delete_api_key": keys.delete(args.provider); return null;
      case "cancel_message": (window as any).__stop = true; return null;
      case "save_conversation": { const c = JSON.parse(args.data); convs.set(c.id, args.data); return null; }
      case "load_conversation": return convs.get(args.id);
      case "delete_conversation": convs.delete(args.id); return null;
      case "list_conversations":
        return [...convs.values()].map((d) => JSON.parse(d)).sort((a, b) => b.updated_at - a.updated_at);
      case "export_markdown": return `C:\\Users\\voce\\Downloads\\${args.fileName}.md`;
      case "load_memory": return (window as any).__mem ?? "";
      case "save_memory": (window as any).__mem = args.markdown; return "C:\\Users\\voce\\AppData\\Roaming\\com.elchef.prunkie\\memoria.md";
      case "save_handoff":
        return `C:\\Users\\voce\\AppData\\Roaming\\com.elchef.prunkie\\handoffs\\${args.conversationId}\\handoff-demo.md`;
      case "send_message": {
        const ch = args.onEvent;
        const sys = String(args.request.system ?? "");
        const isSummary = sys.includes("handoff writer");
        const isMemory = sys.includes("long-term memory file");
        if (!isSummary && !isMemory) (window as any).__lastRequest = { provider: args.provider, ...args.request };
        (window as any).__stop = false;
        const text = isSummary ? SUMMARY : isMemory ? MEMORY : SAMPLE;
        for (const word of text.split(/(?<=\s)/)) {
          if ((window as any).__stop) { ch.onmessage({ type: "stopped" }); return null; }
          await new Promise((r) => setTimeout(r, 18));
          ch.onmessage({ type: "delta", text: word });
        }
        ch.onmessage({ type: "done" });
        return null;
      }
      default:
        return null;
    }
  });
}
