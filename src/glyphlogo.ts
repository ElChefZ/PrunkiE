// A logo do PrunkiE desenhada em caracteres, que se forma e some como texto de terminal.
// As grades saem de assets/logo/prunkie-logo-512.png: k = contorno, w = marfim, a = âmbar.

const BIG = [
  "      kkakk                      kkakk      ",
  "      kkakk     kkkkkkkkkkkk     kkakk      ",
  "         kkkkkkwwwwwwwwwwwwwwkkkkkk         ",
  "         kkwwwwwwwwwwwwwwwwwwwwwwkkk        ",
  "       kkwwwwwwwwwwwwwwwwwwwwwwwwwwwk       ",
  "      kwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkk     ",
  "     kwwwwwwaaaaawwwwwwwwwwaaaaaawwwwwk     ",
  "    kkwwwwwwwwaawwwwwwwwwwwwaawwwwwwwwkk    ",
  " kkwkwwwwwwaaaaaaaawwwwwwaaaaaaaawwwwwwkwkk ",
  " kwwkwwwwwwaakkkkkaawwwwaaakkkkkaawwwwwkwwk ",
  " kwwkkwwwwwaakkkkkaawwwwwaakkkkkawwwwwwkwwk ",
  " kwwkkwwwwwwaaaaaawwwwwwwwaaaaaawwwwwwkkwwk ",
  "  kkkkwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkkkk  ",
  "     kkwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkk     ",
  "      kkwwwwwwwwkkkkkkkkkkkkwwwwwwwwwk      ",
  "       kkwwwwwwwwwwwwwwwwwwwwwwwwwwkk       ",
  "         kkwwwwwwwwwwwwwwwwwwwwwwkk         ",
  "            kkkkwwwwwwwwwwwwkkkkk           ",
  "                  kkkkkkkk                  ",
];
const MINI = [
  "   kkk          kkk   ",
  "    kkwwwwwwwwwwkk    ",
  "   kwwwwwwwwwwwwwwk   ",
  "  kwwwaawwwwwwaawwwk  ",
  " wkwwaakaawwaakaawwkw ",
  "kwkwwaakkawwaakkawwkwk",
  " wkwwwwwwwwwwwwwwwwkw ",
  "   kwwwwwwwwwwwwwwk   ",
  "     kwwwwwwwwwwk     ",
];

const FINAL: Record<string, string> = { k: "#", w: ":", a: "@" };
const NOISE = "01<>/\\[]{}*+=~$%&?";
const TICK = 80; // ms por passo
const reduced = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

interface Cell { el: HTMLSpanElement; kind: string; at: number }

/**
 * Cria a logo em caracteres.
 * `big`: tela inicial, fica formada por bastante tempo. `mini`: indicador de "pensando", ciclo curto.
 * Com "reduzir movimento" ligado no sistema, a logo aparece parada.
 */
export function glyphLogo(size: "big" | "mini"): HTMLElement {
  const rows = size === "big" ? BIG : MINI;
  const pre = document.createElement("pre");
  pre.className = `glyph-logo ${size}`;
  pre.setAttribute("aria-hidden", "true");
  const cells: Cell[] = [];
  for (const row of rows) {
    for (const ch of row) {
      if (ch === " ") { pre.append(" "); continue; }
      const el = document.createElement("span");
      el.className = `g-${ch}`;
      el.textContent = FINAL[ch];
      pre.append(el);
      cells.push({ el, kind: ch, at: 0 });
    }
    pre.append("\n");
  }
  if (reduced()) return pre;

  // Tempos em passos: formar, ficar, sumir, pausa.
  const [form, hold, fade, gap] = size === "big" ? [26, 300, 22, 40] : [12, 10, 10, 4];
  const SCRAMBLE = 3; // passos piscando antes de assentar ou sumir
  const total = form + hold + fade + gap;
  const shuffle = () => { for (const c of cells) c.at = Math.random(); };
  const set = (c: Cell, state: "off" | "hot" | "on") => {
    if (c.el.dataset.s === state && state !== "hot") return;
    c.el.dataset.s = state;
    c.el.textContent = state === "hot" ? NOISE[(Math.random() * NOISE.length) | 0] : FINAL[c.kind];
  };
  for (const c of cells) set(c, "off");
  shuffle();
  let step = 0;
  let seen = false;
  const timer = setInterval(() => {
    if (!pre.isConnected) { if (seen) clearInterval(timer); return; }
    seen = true;
    if (pre.offsetParent === null) return; // escondida (conversa aberta): não gasta nada
    const s = step % total;
    if (s === 0) shuffle();
    for (const c of cells) {
      if (s < form + SCRAMBLE) {
        const start = c.at * form;
        set(c, s < start ? "off" : s < start + SCRAMBLE ? "hot" : "on");
      } else if (s < form + hold) {
        set(c, "on");
      } else if (s < form + hold + fade + SCRAMBLE) {
        const start = form + hold + c.at * fade;
        set(c, s < start ? "on" : s < start + SCRAMBLE ? "hot" : "off");
      } else {
        set(c, "off");
      }
    }
    step++;
  }, TICK);
  return pre;
}
