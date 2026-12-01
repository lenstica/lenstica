// What just happened, briefly: shown by Toasts in a corner of the window.

export interface Toast {
  id: number;
  text: string;
  ok: boolean;
}

export const toasts = $state<Toast[]>([]);

/** Show `text` for a few seconds; a problem (not `ok`) for longer. */
export function toast(text: string, ok: boolean) {
  const id = Date.now() + Math.random();
  toasts.push({ id, text, ok });
  setTimeout(() => {
    const at = toasts.findIndex((t) => t.id === id);
    if (at >= 0) toasts.splice(at, 1);
  }, ok ? 3500 : 7000);
}
