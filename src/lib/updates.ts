// Comprobación manual de actualizaciones contra las versiones publicadas en GitHub.
// Solo se hace cuando la persona pulsa «Buscar actualizaciones»: Astra no se
// conecta a internet por su cuenta y no envía ningún dato (la petición es un GET
// anónimo a la API pública de GitHub).

export const REPO = "jgr-ry/Astra-Video-Editor";
export const RELEASES_URL = `https://github.com/${REPO}/releases`;
const LATEST_API = `https://api.github.com/repos/${REPO}/releases/latest`;

export type UpdateResult =
  | { kind: "upToDate"; current: string; latest: string }
  | { kind: "available"; current: string; latest: string; url: string; notes: string }
  | { kind: "noReleases"; current: string };

/** Partes numéricas de una versión «v1.2.3-beta.1» → [1, 2, 3] y la etiqueta previa. */
function parse(v: string): { nums: number[]; pre: string } {
  const clean = v.trim().replace(/^v/i, "");
  const [core = "", pre = ""] = clean.split(/-(.*)/s, 2);
  const nums = core.split(".").map((p) => Number.parseInt(p, 10) || 0);
  while (nums.length < 3) nums.push(0);
  return { nums, pre };
}

/** Compara dos versiones semánticas: negativo si a < b, 0 si iguales, positivo si a > b. */
export function compareVersions(a: string, b: string): number {
  const pa = parse(a);
  const pb = parse(b);
  for (let i = 0; i < Math.max(pa.nums.length, pb.nums.length); i++) {
    const d = (pa.nums[i] ?? 0) - (pb.nums[i] ?? 0);
    if (d !== 0) return d;
  }
  // Una versión sin etiqueta previa (1.0.0) es posterior a cualquier 1.0.0-beta.
  if (!pa.pre && pb.pre) return 1;
  if (pa.pre && !pb.pre) return -1;
  return pa.pre.localeCompare(pb.pre, "en", { numeric: true });
}

/** Consulta la última versión publicada (no incluye borradores ni preversiones). */
export async function checkForUpdates(current: string, fetcher: typeof fetch = fetch): Promise<UpdateResult> {
  const res = await fetcher(LATEST_API, { headers: { Accept: "application/vnd.github+json" } });
  if (res.status === 404) return { kind: "noReleases", current };
  if (!res.ok) throw new Error(`GitHub respondió ${res.status}`);
  const data = (await res.json()) as { tag_name?: string; html_url?: string; body?: string };
  const latest = (data.tag_name ?? "").replace(/^v/i, "");
  if (!latest) return { kind: "noReleases", current };
  if (compareVersions(latest, current) > 0) {
    const url = data.html_url?.startsWith(RELEASES_URL) ? data.html_url : RELEASES_URL;
    return { kind: "available", current, latest, url, notes: (data.body ?? "").trim() };
  }
  return { kind: "upToDate", current, latest };
}
