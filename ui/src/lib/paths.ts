// Long paths shortened to their start and end, "~/Developer/…/package.json",
// the whole path being shown on hover. The end keeps as many folders as it
// takes to tell the paths shown together apart.

const LONG = 40;

const parts = (path: string) => path.split("/");

/** `path` shortened, keeping enough of its end to differ from each of `others`. */
export function shortPath(path: string, others: string[] = []): string {
  if (path.length <= LONG || !path.includes("/")) return path;
  const p = parts(path);
  const head = p[0] === "~" || p[0] === "" ? p.slice(0, 2) : p.slice(0, 1);
  const rest = p.slice(head.length);
  const ending = (n: number, of: string[]) => of.slice(-n).join("/");
  let keep = 1;
  while (keep < rest.length - 1 && others.some((o) => o !== path && ending(keep, parts(o)) === ending(keep, p))) keep++;
  if (keep >= rest.length - 1) return path;
  return [...head, "…", ...rest.slice(-keep)].join("/");
}
