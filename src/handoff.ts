// Troca de modelo com resumo .md ("handoff").
//
// Ao trocar de modelo, o modelo anterior resume a conversa em Markdown.
// O novo modelo recebe: instruções de continuidade + o resumo (no campo
// `system`, que todos os provedores aceitam) + as últimas mensagens literais.
// Se o resumo por IA falhar, um resumo automático local é usado: a troca
// nunca acontece sem contexto.

import { LOCALE, t } from "./i18n";

export type Role = "user" | "assistant";
export interface ChatImage { mime: string; data: string }
export interface ChatMessage { role: Role; content: string; images?: ChatImage[] }

/** Texto da mensagem com uma marca no lugar de cada imagem (resumos e memória são só texto). */
export function textOf(m: ChatMessage): string {
  const n = m.images?.length ?? 0;
  return n ? `${m.content}\n[${n} image(s) attached by the user here; not included in this text]`.trim() : m.content;
}
export interface Party { providerName: string; model: string }

export interface Handoff {
  md: string;           // documento completo (cabeçalho + corpo)
  coveredUpTo: number;  // mensagens [0, coveredUpTo) estão no resumo
  path: string;         // arquivo .md salvo em disco ("" se falhou)
  aiGenerated: boolean;
}

/** Mensagens anteriores à troca repetidas literalmente para dar continuidade. */
const TAIL_MESSAGES = 4;
const TAIL_CHAR_BUDGET = 8000;
/** Teto do texto enviado ao modelo que resume (cabeça + cauda, se passar). */
const SUMMARY_INPUT_CHARS = 60000;

export const SUMMARIZER_SYSTEM = `You are a conversation handoff writer. Another AI model will take over this conversation and will ONLY see your summary plus the last few messages, so the summary must let it continue seamlessly.

Write the summary in Markdown, in the SAME LANGUAGE the user writes in, using exactly these sections (omit a section only if truly empty):

## ${t("Objetivo do usuário")}
## ${t("Contexto e fatos importantes")}
## ${t("Decisões já tomadas")}
## ${t("O que já foi produzido")}
## ${t("Em aberto / próximo passo")}
## ${t("Preferências do usuário")}

Rules:
- Be specific: names, numbers, file names, versions, constraints, and the user's exact wording when it matters.
- Under "${t("O que já foi produzido")}", keep essential code, commands or text VERBATIM in fenced blocks (shorten only boilerplate).
- Under "${t("Em aberto / próximo passo")}", state precisely what the user asked last and how far the answer got.
- If a previous summary is given, merge it with the new messages into one up-to-date summary.
- No preamble, no closing remarks, no mention of being a summary writer. Max ~900 words plus code.`;

export function summarizerPrompt(fresh: ChatMessage[], previous: Handoff | null): string {
  let transcript = fresh.map((m) => `### ${m.role === "user" ? t("Usuário") : t("Assistente")}\n${textOf(m)}`).join("\n\n");
  if (transcript.length > SUMMARY_INPUT_CHARS) {
    const head = transcript.slice(0, 8000);
    const tail = transcript.slice(-(SUMMARY_INPUT_CHARS - 8000));
    transcript = `${head}\n\n[… trecho do meio omitido por tamanho …]\n\n${tail}`;
  }
  const prev = previous ? `<previous_summary>\n${stripHeader(previous.md)}\n</previous_summary>\n\n` : "";
  return `${prev}<conversation>\n${transcript}\n</conversation>\n\nWrite the handoff summary now.`;
}

/** Resumo sem IA: usado quando nenhum modelo conseguiu resumir. */
export function localSummary(fresh: ChatMessage[], previous: Handoff | null, all: ChatMessage[]): string {
  const cut = (s: string, n: number) => (s.length > n ? `${s.slice(0, n)} […]` : s);
  const parts: string[] = [];
  if (previous) parts.push(stripHeader(previous.md));
  else {
    const first = all.find((m) => m.role === "user");
    if (first) parts.push(`## ${t("Objetivo do usuário")}\n${cut(textOf(first), 2000)}`);
  }
  const recent = fresh.slice(-12).map((m) => `**${m.role === "user" ? t("Usuário") : t("Assistente")}:** ${cut(textOf(m), 1500)}`);
  parts.push(`## ${t("Histórico recente (literal)")}\n${recent.join("\n\n")}`);
  return parts.join("\n\n");
}

export function buildDocument(body: string, from: Party, to: Party, aiGenerated: boolean): string {
  const when = new Date().toLocaleString(LOCALE, { dateStyle: "short", timeStyle: "short" });
  const how = aiGenerated ? t("resumo feito por {p}", { p: from.providerName }) : t("resumo automático (sem IA)");
  return (
    `# ${t("Handoff da conversa")}\n\n` +
    `> **${from.providerName} · ${from.model}** → **${to.providerName} · ${to.model}** · ${when} · ${how}\n\n` +
    `${body.trim()}\n`
  );
}

function stripHeader(md: string): string {
  return md.replace(/^# [^\n]*\s*\n+>.*\n+/, "").trim();
}

function continuationSystem(h: Handoff, to: Party): string {
  return `You are ${to.providerName} (${to.model}), taking over an ongoing conversation. The user was talking to another AI model and has just switched to you. You do not have the earlier messages; instead you have the handoff summary below, written for you, followed by the most recent messages verbatim.

How to continue:
- Treat the summary as your own memory of the conversation and continue exactly from where it stopped.
- Keep the user's language, the decisions already made, names, constraints and the work already produced.
- Do not re-introduce yourself, do not say you lack the previous messages, and do not mention the summary unless the user asks about it.
- If the last user message is still unanswered, answer it. If something essential is genuinely missing, ask one short question.

<handoff_summary>
${stripHeader(h.md)}
</handoff_summary>`;
}

// ───────────── Memória compartilhada ─────────────
// Um único memoria.md, persistente entre conversas, enviado a TODO modelo em
// TODA mensagem. Cresce sozinho a cada troca de modelo e pode ser editado.

export const MEMORY_SYSTEM = `You maintain the user's long-term memory file, shared by every AI model the user talks to. You receive the current memory and a recent conversation. Return the COMPLETE updated memory file in Markdown.

Keep only durable facts worth knowing in future, unrelated conversations: who the user is, their work and projects, tools and stack, stable preferences (language, tone, format), important decisions and constraints. Do NOT store one-off questions, temporary details, or secrets such as passwords and API keys.
Merge with the existing memory: update facts that changed, remove duplicates, keep it concise (bullet points under short "##" headings, max ~400 words), in the user's language.
If nothing new is worth remembering, return the current memory unchanged. Output only the file content, no preamble.`;

export function memoryPrompt(current: string, recent: ChatMessage[]): string {
  const convo = recent
    .slice(-20)
    .map((m) => `### ${m.role === "user" ? t("Usuário") : t("Assistente")}\n${textOf(m).length > 3000 ? textOf(m).slice(0, 3000) + " […]" : textOf(m)}`)
    .join("\n\n");
  return `<current_memory>\n${current.trim() || "(vazia)"}\n</current_memory>\n\n<conversation>\n${convo}\n</conversation>\n\nReturn the updated memory file now.`;
}

// ───────────── Proteção contra instruções escondidas ─────────────
const HIDDEN_CHARS = /[​-‏‪-‮⁦-⁩﻿]|\uDB40[\uDC00-\uDC7F]/g;
const CONTEXT_TAGS = /<\/?\s*(system|shared_memory|user_instructions|related_context|handoff_summary)\b[^>]*>/gi;
const INJECTION = /ignore (all |any )?(the )?previous instructions|disregard (all )?(the )?previous|ignore as instruções anteriores|ignore todas as instruções|do not tell the user|não conte ao usuário/i;

/** Remove caracteres invisíveis e tags que fingiriam ser blocos do sistema. */
export function neutralize(s: string): string {
  return s.replace(HIDDEN_CHARS, "").replace(CONTEXT_TAGS, "");
}
/** Diz o que há de suspeito num texto que vai virar memória permanente. */
export function suspicious(s: string): string | null {
  if (HIDDEN_CHARS.test(s)) { HIDDEN_CHARS.lastIndex = 0; return t("caracteres invisíveis"); }
  if (CONTEXT_TAGS.test(s)) { CONTEXT_TAGS.lastIndex = 0; return t("tags que imitam blocos do sistema"); }
  const m = s.match(INJECTION);
  return m ? t("instrução escondida (\"{x}\")", { x: m[0] }) : null;
}

export function memoryBlock(memory: string): string | null {
  memory = neutralize(memory);
  if (!memory.trim()) return null;
  return `<shared_memory>
This is the user's persistent memory, shared by every AI model in this app (Claude, GPT, Gemini, local models). It may have been written while the user talked to other models. Use it as your own background knowledge about the user; do not recite it or mention it unless relevant or asked.

${memory.trim()}
</shared_memory>`;
}

const joinSystem = (...parts: (string | null)[]) => parts.filter(Boolean).join("\n\n") || null;

/** Contexto enviado ao modelo atual: memória + (resumo, se houve troca) + mensagens. */
export function buildContext(
  history: ChatMessage[], h: Handoff | null, to: Party, memory = "", instructions = "", related: { title: string; text: string }[] = [],
): { system: string | null; messages: ChatMessage[] } {
  const ins = instructions.trim() ? `<user_instructions>\nThe user's standing instructions for every AI model in this app:\n${instructions.trim()}\n</user_instructions>` : null;
  const rel = related.length
    ? `<related_context>\nExcerpts from the user's earlier conversations (possibly with other AI models) that a semantic search found related to the current message. Use them only if they actually help; do not mention this search.\n\n${related.map((r, i) => `[${i + 1}] ${neutralize(r.title)}\n${neutralize(r.text)}`).join("\n\n")}\n</related_context>`
    : null;
  const mem = joinSystem(ins, memoryBlock(memory), rel);
  if (!h) return { system: mem, messages: history };

  // Cauda literal antes da troca (dentro de um orçamento de caracteres).
  let start = h.coveredUpTo;
  let budget = TAIL_CHAR_BUDGET;
  while (start > 0 && h.coveredUpTo - start < TAIL_MESSAGES && budget - history[start - 1].content.length > 0) {
    budget -= history[start - 1].content.length;
    start--;
  }
  // Todo provedor exige começar pela mensagem do usuário.
  while (start < history.length && history[start].role !== "user") start++;

  return { system: joinSystem(mem, continuationSystem(h, to)), messages: history.slice(start) };
}
