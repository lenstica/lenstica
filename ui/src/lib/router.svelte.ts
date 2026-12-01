// Which page the window shows, in the address (`#<page>/<sub>`), and where
// Back and Forward go. Pages load what they need themselves.
import { post } from "./api";

/** `#overview`, `#<category>`, `#<category>/<lens|key>` for one finding,
 * `#assets/<kind>`, `#settings` or `#settings/<section>`. */
export interface Route {
  page: string;
  /** The finding on a category page, the kind of asset, or the section of Settings. */
  sub: string | null;
}

export function parseRoute(hash: string): Route {
  const [page, ...rest] = hash.replace(/^#/, "").split("/");
  // `findings` and `lenses` were pages before there were categories.
  if (!page || page === "findings" || page === "lenses") return { page: "overview", sub: null };
  return { page, sub: rest.length ? decodeURIComponent(rest.join("/")) : null };
}

/** The page shown. `route` is a new object each time a page is shown, the
 * same one asked for again included, so a page can tell. */
export const router = $state({ route: parseRoute(location.hash) });

const past: Route[] = [];
const future: Route[] = [];

/** Go to a page, remembering the one left for Back. */
export function go(page: string, sub: string | null = null) {
  const { route } = router;
  // Asked again for the page already shown (the menu's Show in Lenstica for
  // the same finding): show it afresh, but it is not a step to go back to.
  if (page !== route.page || sub !== route.sub) {
    past.push(route);
    future.length = 0;
  }
  show({ page, sub });
}

export function back() {
  const to = past.pop();
  if (!to) return;
  future.push(router.route);
  show(to);
}

export function forward() {
  const to = future.pop();
  if (!to) return;
  past.push(router.route);
  show(to);
}

function show({ page, sub }: Route) {
  router.route = { page, sub };
  history.replaceState(null, "", `#${sub ? `${page}/${encodeURIComponent(sub)}` : page}`);
  rendered();
}

/** Tell the app which page is shown. */
export const rendered = () => post({ type: "rendered", page: router.route.page });
