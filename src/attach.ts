// Anexos de qualquer tipo: junta os arquivos e pastas escolhidos ou arrastados, para o app copiar ao projeto.

export interface Picked { file: File; path: string }

/** Pastas que só atrapalham: dependências, saídas de build, controle de versão. */
const SKIP_DIRS = new Set([
  ".git", ".svn", ".hg", "node_modules", "target", "dist", "build", "out", ".next", ".nuxt", ".venv", "venv", "env",
  "__pycache__", ".idea", ".vscode", ".gradle", ".cache", "vendor", "bin", "obj", ".godot", ".import", "coverage", ".turbo",
]);
const SKIP_FILES = /^(package-lock\.json|yarn\.lock|pnpm-lock\.yaml|cargo\.lock|poetry\.lock|composer\.lock|thumbs\.db|desktop\.ini|\.ds_store)$/i;

const MAX_FILES = 400;

const skipped = (path: string) => {
  const parts = path.split("/");
  return parts.slice(0, -1).some((p) => SKIP_DIRS.has(p.toLowerCase())) || SKIP_FILES.test(parts[parts.length - 1]);
};

/** Arquivos de um <input type="file"> (com ou sem webkitdirectory). */
export function fromInput(files: FileList | null): Picked[] {
  return [...(files ?? [])]
    .map((file) => ({ file, path: (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name }))
    .filter((p) => !skipped(p.path));
}

/** Arquivos e pastas arrastados para a janela (as pastas são percorridas por dentro). */
export async function fromDrop(dt: DataTransfer): Promise<Picked[]> {
  const entries = [...dt.items].map((i) => (i.kind === "file" ? i.webkitGetAsEntry?.() : null)).filter((e): e is FileSystemEntry => !!e);
  if (!entries.length) return fromInput(dt.files);
  const out: Picked[] = [];
  const walk = async (entry: FileSystemEntry, prefix: string): Promise<void> => {
    if (out.length >= MAX_FILES * 5) return;
    const path = prefix + entry.name;
    if (entry.isFile) {
      if (skipped(path)) return;
      const file = await new Promise<File | null>((ok) => (entry as FileSystemFileEntry).file(ok, () => ok(null)));
      if (file) out.push({ file, path });
      return;
    }
    if (SKIP_DIRS.has(entry.name.toLowerCase())) return;
    const reader = (entry as FileSystemDirectoryEntry).createReader();
    for (;;) {
      const batch = await new Promise<FileSystemEntry[]>((ok) => reader.readEntries(ok, () => ok([])));
      if (!batch.length) break;
      for (const e of batch) await walk(e, `${path}/`);
    }
  };
  for (const e of entries) await walk(e, "");
  return out;
}

export function toBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
