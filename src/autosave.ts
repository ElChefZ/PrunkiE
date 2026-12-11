// Salvar sozinho: o app acha na resposta do modelo os blocos de código que são arquivos
// (com nome de arquivo) e os grava na pasta do projeto da conversa. Não depende de o modelo
// saber chamar ferramenta: modelos locais pequenos só precisam escrever o bloco.

export interface FoundFile { path: string; content: string; lang: string }

/** Extensão → linguagens de cerca que combinam com ela. */
const LANGS: Record<string, string[]> = {
  html: ["html", "htm", "xml", "xhtml"], htm: ["html", "htm"], css: ["css", "scss"], scss: ["scss", "css"],
  js: ["js", "javascript", "jsx", "mjs", "node"], mjs: ["js", "javascript"], cjs: ["js", "javascript"], jsx: ["jsx", "js", "javascript"],
  ts: ["ts", "typescript"], tsx: ["tsx", "ts", "typescript"], json: ["json", "jsonc"], py: ["py", "python"],
  rs: ["rs", "rust"], md: ["md", "markdown"], txt: ["txt", "text", "plaintext"], csv: ["csv"], svg: ["svg", "xml", "html"],
  ps1: ["ps1", "powershell", "pwsh"], bat: ["bat", "cmd", "batch"], sh: ["sh", "bash", "shell", "zsh"],
  sql: ["sql"], yaml: ["yaml", "yml"], yml: ["yaml", "yml"], toml: ["toml"], xml: ["xml"], java: ["java"],
  c: ["c"], h: ["c", "cpp"], cpp: ["cpp", "c++"], cs: ["cs", "csharp"], go: ["go", "golang"], php: ["php"],
  rb: ["rb", "ruby"], kt: ["kt", "kotlin"], swift: ["swift"], vue: ["vue", "html"], svelte: ["svelte", "html"],
  ini: ["ini"], env: ["env"], gd: ["gd", "gdscript"], lua: ["lua"], dart: ["dart"],
};
/** Cercas de comando de terminal: só viram arquivo com nome explícito na própria cerca. */
const SHELL = new Set(["powershell", "pwsh", "ps", "cmd", "bash", "sh", "shell", "console", "terminal", "zsh"]);

/** Texto antes do bloco que indica um trecho, não um arquivo completo. */
const PARTIAL = /\b(adicion|acrescent|insira|inserir|cole |dentro d|no final|no fim|trecho|parte d|substitua|troque|altere|mude|add |append|insert|inside|snippet|replace|change|section of|excerto|fragmento|fragment)/i;

/** Um nome de arquivo plausível (relativo, com extensão conhecida). */
const FILE_RE = /(?:^|[\s`*"'(\[:])((?:[\w\-]+\/)*[\w\-][\w.\-]*\.([a-z0-9]{1,6}))(?=$|[\s`*"'),:\].])/gi;

function names(line: string): { path: string; ext: string }[] {
  const out: { path: string; ext: string }[] = [];
  for (const m of line.matchAll(FILE_RE)) {
    const ext = m[2].toLowerCase();
    if (LANGS[ext] && !/^https?$/i.test(m[1]) && !/^www\./i.test(m[1])) out.push({ path: m[1].replace(/^\.\//, ""), ext });
  }
  return out;
}

const fits = (ext: string, lang: string) => !lang || !LANGS[ext] || LANGS[ext].includes(lang) || !Object.values(LANGS).some((l) => l.includes(lang));

/** Nome hostil? (o Rust confere de novo; aqui só evita mostrar lixo) */
const safe = (p: string) => p.length <= 200 && !p.startsWith("-") && !p.startsWith("/") && !p.includes("..") && !p.includes(":") && !/(^|\/)\./.test(p);

/**
 * Os arquivos de uma resposta. Onde o nome é procurado, em ordem:
 * 1. na linha da cerca: ```html limpezas.html  ou  ```limpezas.html  ou  ```html title="limpezas.html"
 * 2. na primeira linha do código, como comentário: <!-- limpezas.html -->, // arquivo: app.js, # app.py
 * 3. nas duas linhas de texto logo antes do bloco: "**limpezas.html**", "Arquivo `app.js`:"
 * 4. sem nome, mas é uma página HTML completa: o nome .html que o usuário citou, ou index.html.
 */
export function findFiles(answer: string, userText = ""): FoundFile[] {
  const lines = answer.replace(/\r\n/g, "\n").split("\n");
  const found = new Map<string, FoundFile>();
  const asked = names(userText);
  for (let i = 0; i < lines.length; i++) {
    const open = /^(\s*)(`{3,}|~{3,})\s*(.*)$/.exec(lines[i]);
    if (!open) continue;
    const fence = open[2];
    let j = i + 1;
    while (j < lines.length && !new RegExp(`^\\s*${fence[0]}{${fence.length},}\\s*$`).test(lines[j])) j++;
    if (j >= lines.length) break; // bloco ainda aberto (resposta cortada): não salva pela metade
    const indent = open[1].length;
    const body = lines.slice(i + 1, j).map((l) => l.slice(Math.min(indent, /^ */.exec(l)![0].length)));
    const info = open[3].trim();
    const start = i;
    i = j;
    if (!body.some((l) => l.trim())) continue;
    const words = info.replace(/(?:title|file|filename|name)\s*=\s*["']?([^"'\s]+)["']?/i, "$1").split(/\s+/).filter(Boolean);
    let lang = (words[0] ?? "").toLowerCase();
    let path = "";
    // 1. nome na cerca
    for (const w of words) {
      const n = names(` ${w} `)[0];
      if (n) { path = n.path; if (w === words[0]) lang = n.ext; break; }
    }
    // A cerca tem um nome, mas ele foi recusado (caminho absoluto, ".."): não salva com outro nome.
    if (!path && words.some((w) => /\.[a-z0-9]{1,6}$/i.test(w) && /[\\/:]/.test(w))) continue;
    if (path && !safe(path)) continue;
    // 2. comentário na primeira linha
    let content = body.join("\n");
    if (!path) {
      const first = body.find((l) => l.trim()) ?? "";
      const c = /^\s*(?:<!--|\/\/|#|\/\*|--|;)\s*(?:(?:arquivo|file|filename|nome|salvar como|save as)\s*:?\s*)?([\w\-./]+\.[a-z0-9]{1,6})\s*(?:-->|\*\/)?\s*$/i.exec(first);
      if (c && names(` ${c[1]} `)[0]) {
        path = names(` ${c[1]} `)[0].path;
      }
    }
    if (SHELL.has(lang) && !path) continue;
    // 3. texto logo antes do bloco
    if (!path) {
      for (let k = start - 1, seen = 0; k >= 0 && seen < 2; k--) {
        if (!lines[k].trim()) continue;
        seen++;
        // "No seu index.html, adicione:" é um trecho para encaixar, não o arquivo inteiro.
        if (PARTIAL.test(lines[k])) break;
        const cand = names(lines[k]).filter((n) => fits(n.ext, lang));
        if (cand.length) { path = cand[cand.length - 1].path; break; }
        if (/^\s*(`{3,}|~{3,})/.test(lines[k])) break;
      }
    }
    // 4. página HTML completa sem nome
    if (!path && /^\s*(<!doctype html|<html)/i.test(content)) {
      path = asked.find((n) => n.ext === "html" || n.ext === "htm")?.path ?? "index.html";
    }
    if (!path || !safe(path)) continue;
    const ext = path.split(".").pop()!.toLowerCase();
    if (!fits(ext, lang)) continue;
    if (!content.endsWith("\n")) content += "\n";
    found.set(path.toLowerCase(), { path, content, lang });
  }
  return [...found.values()];
}

/** Nomes de arquivo que não dizem nada sobre o projeto. */
const GENERIC = new Set(["index", "main", "app", "style", "styles", "script", "readme", "codigo", "code", "page", "pagina", "test", "teste"]);

/**
 * Nome de pasta para o projeto criado sozinho: o nome do arquivo principal ("limpezas.html" → "limpezas"),
 * ou o título da conversa. Sem pontos: o Explorador do Windows não abre pastas como "app limpezas.html para".
 */
export function projectNameFrom(title: string, files: string[] = []): string {
  for (const f of files) {
    const base = (f.split("/").pop() ?? "").replace(/\.[^.]+$/, "").replace(/[^\p{L}\p{N} _-]/gu, " ").replace(/\s+/g, " ").trim();
    if (base.length >= 3 && !GENERIC.has(base.toLowerCase())) return base.slice(0, 40);
  }
  const s = title.normalize("NFC").replace(/\b[\w-]+\.([a-z0-9]{1,6})\b/gi, (m) => m.replace(/\.[^.]+$/, "")).replace(/[<>:"/\\|?*.\u0000-\u001f]/g, " ").replace(/\s+/g, " ").trim();
  const short = s.length > 40 ? s.slice(0, 40).replace(/\s+\S*$/, "") : s;
  return short || "arquivos";
}
