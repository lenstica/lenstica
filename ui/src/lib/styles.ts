// Classes for parts drawn by Bits UI primitives (a select's list, the project
// picker's list), which take a class rather than one of our components.

/** A floating surface: a select's options, the project picker; rounded to
    hold its pill-shaped options with an even margin. It fades and scales in
    and out (animate-pop, app.css). */
export const popover =
  "z-50 rounded-[20px] border border-rim bg-panel/95 shadow-card outline-none backdrop-blur-xl animate-pop";

/** How far below its button a floating surface opens, everywhere. */
export const popoverOffset = 6;

/** Every button that opens a menu, popover or select: a pill, as Button's
    secondary is, with an open state; "on" (`data-active="true"`) when it
    holds a choice, as the filter does. */
export const trigger =
  "pill-text inline-flex h-control min-w-0 shrink-0 items-center gap-2 rounded-full border border-line bg-panel pl-3.5 pr-2.5 text-base font-medium text-fg shadow-card transition-colors hover:border-line-strong hover:bg-raised data-[state=open]:border-rim data-[state=open]:bg-glass-strong data-[active=true]:border-rim data-[active=true]:bg-glass-strong data-[disabled]:pointer-events-none data-[disabled]:opacity-45";

/** The arrow at the end of a trigger. */
export const chevron = "shrink-0 text-muted";

/** One option in a floating list; highlighted by keyboard or pointer. Options
    next to each other keep a little space, so a highlighted one stays apart
    from the selected one. */
export const option =
  "flex min-h-control [&+&]:mt-1 cursor-default items-center gap-2 rounded-full px-3 text-base outline-none data-[highlighted]:bg-glass-strong data-[selected]:bg-glass-strong";

/** The search field at the top of a floating list. */
export const listSearch =
  "h-control w-full border-b border-line bg-transparent px-3 text-base text-fg outline-none placeholder:text-faint";
