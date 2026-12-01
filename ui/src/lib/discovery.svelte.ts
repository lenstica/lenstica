// What is on this machine, by kind of asset, as last looked for: the
// sidebar's counts and the asset pages.
import { listAssets } from "./api";
import { KINDS } from "./assets";
import type { AssetKind, Discovery } from "./types";

export const discovery = $state({
  found: {} as Partial<Record<AssetKind, Discovery>>,
  /** When each kind was last looked for, and which are being looked for now. */
  at: {} as Partial<Record<AssetKind, number>>,
  loading: [] as AssetKind[],
  /** Why the last look for a kind failed. */
  errors: {} as Partial<Record<AssetKind, string>>,
});

/** Look for these kinds of asset (every kind by default). A kind looked for
 * in the last 15 seconds, or being looked for now, is left alone unless `again`. */
export function loadAssets(kinds: AssetKind[] = KINDS, again = false) {
  const now = Date.now();
  const asking = kinds.filter((k) => !discovery.loading.includes(k) && (again || now - (discovery.at[k] ?? 0) > 15_000));
  if (!asking.length) return;
  discovery.loading.push(...asking);
  listAssets(asking)
    .then((list) => {
      for (const d of list) {
        discovery.found[d.kind] = d;
        discovery.at[d.kind] = Date.now();
      }
      for (const k of asking) delete discovery.errors[k];
    })
    .catch((e) => {
      for (const k of asking) discovery.errors[k] = String(e);
    })
    .finally(() => (discovery.loading = discovery.loading.filter((k) => !asking.includes(k))));
}
