import { t as tl } from "./i18n";
// Busca semântica (embeddings) na memória compartilhada e no histórico.
//
// Cada trecho (seção da memória ou par pergunta/resposta de uma conversa) vira
// um vetor no provedor escolhido (Ollama local, OpenAI ou Gemini). O índice
// fica em embeddings.json e só reprocessa trechos novos ou alterados.

import { invoke } from "@tauri-apps/api/core";

export type EmbedProvider = "ollama" | "openai" | "gemini";
export interface EmbedConfig { provider: EmbedProvider; model: string }
export const DEFAULT_EMBED_MODEL: Record<EmbedProvider, string> = {
  ollama: "nomic-embed-text",
  openai: "text-embedding-3-small",
  gemini: "gemini-embedding-001",
};

export interface Doc { id: string; source: "memory" | "conv"; convId?: string; title: string; text: string }
interface Item extends Doc { vec: number[] }
interface Index { key: string; items: Item[] }
export interface Hit { item: Doc; score: number }

let index: Index | null = null;
let queue: Promise<unknown> = Promise.resolve();
const keyOf = (c: EmbedConfig) => `${c.provider}:${c.model}`;

async function load(c: EmbedConfig): Promise<Index> {
  if (index && index.key === keyOf(c)) return index;
  let ix: Index | null = null;
  try {
    const raw = await invoke<string>("load_index");
    ix = raw ? (JSON.parse(raw) as Index) : null;
  } catch { ix = null; }
  // Trocar de provedor/modelo invalida os vetores antigos.
  index = ix && ix.key === keyOf(c) ? ix : { key: keyOf(c), items: [] };
  return index;
}

function normalize(v: number[]): number[] {
  const n = Math.hypot(...v) || 1;
  return v.map((x) => Math.round((x / n) * 1e5) / 1e5);
}

async function embedTexts(c: EmbedConfig, texts: string[]): Promise<number[][]> {
  const out: number[][] = [];
  for (let i = 0; i < texts.length; i += 32) {
    const part = await invoke<number[][]>("embed", { provider: c.provider, model: c.model, texts: texts.slice(i, i + 32) });
    out.push(...part);
  }
  return out;
}

/** Atualiza o índice para um conjunto de documentos. `scope` diz quais itens antigos esse conjunto substitui. */
export function indexDocs(c: EmbedConfig, docs: Doc[], scope: (d: Doc) => boolean): Promise<void> {
  const job = queue.then(async () => {
    const ix = await load(c);
    const old = new Map(ix.items.map((i) => [i.id, i]));
    const need = docs.filter((d) => old.get(d.id)?.text !== d.text);
    const vecs = need.length ? await embedTexts(c, need.map((d) => d.text)) : [];
    const fresh: Item[] = need.map((d, i) => ({ ...d, vec: normalize(vecs[i] ?? []) })).filter((x) => x.vec.length);
    const reused = docs.filter((d) => old.get(d.id)?.text === d.text).map((d) => ({ ...old.get(d.id)!, title: d.title }));
    ix.items = [...ix.items.filter((i) => !scope(i)), ...reused, ...fresh];
    await invoke("save_index", { data: JSON.stringify(ix) });
  });
  queue = job.catch(() => {});
  return job;
}

export async function search(c: EmbedConfig, query: string, k: number, minScore: number, exclude?: (d: Doc) => boolean): Promise<Hit[]> {
  const ix = await load(c);
  if (!ix.items.length || !query.trim()) return [];
  const [q] = await embedTexts(c, [query]);
  const qv = normalize(q);
  return ix.items
    .filter((it) => !exclude?.(it) && it.vec.length === qv.length)
    .map((it) => ({ item: it, score: it.vec.reduce((s, x, i) => s + x * qv[i], 0) }))
    .filter((h) => h.score >= minScore)
    .sort((a, b) => b.score - a.score)
    .slice(0, k)
    .map(({ item, score }) => ({ item: { id: item.id, source: item.source, convId: item.convId, title: item.title, text: item.text }, score }));
}

export async function indexedCount(c: EmbedConfig): Promise<number> {
  return (await load(c)).items.length;
}

// ───────────── Como cada fonte vira trechos ─────────────
const cut = (s: string, n: number) => (s.length > n ? `${s.slice(0, n)} […]` : s);

export function conversationDocs(convId: string, title: string, msgs: { role: string; content: string }[]): Doc[] {
  const docs: Doc[] = [];
  for (let i = 0; i < msgs.length; i++) {
    if (msgs[i].role !== "user") continue;
    const answer = msgs[i + 1]?.role === "assistant" ? msgs[i + 1].content : "";
    docs.push({
      id: `conv:${convId}:${i}`, source: "conv", convId, title,
      text: cut(`Usuário: ${msgs[i].content}\nAssistente: ${answer}`, 2000),
    });
  }
  return docs;
}

export function memoryDocs(memory: string): Doc[] {
  // Uma seção "## …" por trecho; sem títulos, um parágrafo por trecho.
  const parts = memory.split(/\n(?=##\s)/).flatMap((sec) => (sec.length > 1500 ? sec.split(/\n\s*\n/) : [sec]));
  return parts
    .map((t) => t.trim())
    .filter((t) => t.length > 10)
    .map((t, i) => ({ id: `mem:${i}:${t.length}`, source: "memory" as const, title: tl("Memória compartilhada"), text: cut(t, 2000) }));
}
