// Classes for parts drawn by Bits UI primitives (a select's list, the project
// picker's list), which take a class rather than one of our components.

/** A floating surface: a select's options, the project picker; rounded to
    hold its pill-shaped options with an even margin. */
export const popover =
  "z-50 rounded-[20px] border border-rim bg-panel/95 shadow-card outline-none backdrop-blur-xl";

/** One option in a floating list; highlighted by keyboard or pointer. Options
    next to each other keep a little space, so a highlighted one stays apart
    from the selected one. */
export const option =
  "flex min-h-control [&+&]:mt-1 cursor-default items-center gap-2 rounded-full px-3 text-base outline-none data-[highlighted]:bg-glass-strong data-[selected]:bg-glass-strong";

/** The search field at the top of a floating list. */
export const listSearch =
  "h-control w-full border-b border-line bg-transparent px-3 text-base text-fg outline-none placeholder:text-faint";
