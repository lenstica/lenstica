// Types that follow other types: the keys of the messages, the paths of the settings.

/** Every path through T's nested objects to a Leaf, its keys joined with
 * dots ("settings.title"), so a mistyped one fails the type check. */
export type Paths<T, Leaf, P extends string = ""> = {
  [K in keyof T & string]: T[K] extends Leaf ? `${P}${K}` : Paths<T[K], Leaf, `${P}${K}.`>;
}[keyof T & string];

/** The same as the keys along the way, `["monitor", "notify"]`: a path
 * through objects (not lists) to a value that is a Leaf. */
export type KeyPath<T, Leaf> = {
  [K in keyof T & string]: NonNullable<T[K]> extends Leaf
    ? [K]
    : NonNullable<T[K]> extends readonly unknown[]
      ? never
      : NonNullable<T[K]> extends object
        ? [K, ...KeyPath<NonNullable<T[K]>, Leaf>]
        : never;
}[keyof T & string];

/** What is at `P` in T. */
export type ValueAt<T, P> = P extends [infer K extends keyof T, ...infer Rest] ? (Rest extends [] ? T[K] : ValueAt<NonNullable<T[K]>, Rest>) : never;
