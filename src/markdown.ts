import { Marked } from "marked";
import DOMPurify from "dompurify";
import hljs from "highlight.js/lib/common";
import { t } from "./i18n";

const esc = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

const marked = new Marked({ gfm: true, breaks: false });

marked.use({
  renderer: {
    code({ text, lang }) {
      // A cerca pode trazer o nome do arquivo: ```html limpezas.html  ou  ```limpezas.html
      const words = (lang ?? "").trim().replace(/(?:title|file|filename|name)\s*=\s*["']?([^"'\s]+)["']?/i, "$1").split(/\s+/).filter(Boolean);
      const file = words.find((w) => /^[\w\-./]+\.[a-z0-9]{1,6}$/i.test(w)) ?? "";
      let name = (words[0] ?? "").toLowerCase();
      if (name === file.toLowerCase()) name = file.split(".").pop()!.toLowerCase();
      const known = name && hljs.getLanguage(name);
      const body = known ? hljs.highlight(text, { language: name, ignoreIllegals: true }).value : esc(text);
      return (
        `<div class="code"><div class="code-head"><span>${esc(name || t("texto"))}${file ? ` · ${esc(file)}` : ""}</span>` +
        `<button class="copy" type="button">${t("copiar")}</button></div>` +
        `<pre><code class="hljs">${body}</code></pre></div>`
      );
    },
  },
});

/** Markdown → HTML sanitizado (respostas de modelos nunca executam script). */
export function renderMarkdown(md: string): string {
  const { think, answer, thinking } = splitThink(md);
  const html = (s: string) => DOMPurify.sanitize(marked.parse(s, { async: false }) as string);
  if (!think) return html(answer);
  // Raciocínio do modelo: recolhido sob um clique; aberto só enquanto ele ainda pensa.
  return (
    `<details class="think"${thinking ? " open" : ""}><summary>${t(thinking ? "Raciocinando…" : "Raciocínio")}</summary>` +
    `<div class="think-body">${html(think)}</div></details>` + html(answer)
  );
}

/** Separa o raciocínio (entre <think> e </think>) da resposta. Alguns modelos não escrevem a marca de abertura. */
export function splitThink(md: string): { think: string; answer: string; thinking: boolean } {
  const close = md.indexOf("</think>");
  const start = md.trimStart().startsWith("<think>");
  if (close < 0) {
    return start ? { think: md.trimStart().slice(7).trim(), answer: "", thinking: true } : { think: "", answer: md, thinking: false };
  }
  const think = md.slice(0, close).replace(/^\s*<think>/, "").trim();
  return { think, answer: md.slice(close + 8).trimStart(), thinking: false };
}
