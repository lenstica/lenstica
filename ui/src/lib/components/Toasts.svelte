<script lang="ts">
  // What just happened, briefly. Problems are announced at once; the rest politely.
  // Each slides up and fades in, and fades out; still for those who ask for less motion.
  import { fade, fly } from "svelte/transition";
  import { model } from "../model.svelte";

  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
</script>

<div class="pointer-events-none fixed bottom-4 right-4 z-50 flex flex-col items-end gap-2" aria-live="polite">
  {#each model.toasts as toast (toast.id)}
    <div
      role={toast.ok ? "status" : "alert"}
      in:fly={{ y: 8, duration: still ? 0 : 180 }}
      out:fade={{ duration: still ? 0 : 120 }}
      class="pointer-events-auto max-w-md rounded-lg px-3.5 py-2.5 text-sm shadow-card {toast.ok ? 'bg-primary text-on-primary' : 'bg-critical-strong text-on-critical'}"
    >
      {toast.text}
    </div>
  {/each}
</div>
