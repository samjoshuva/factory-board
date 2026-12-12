/** The text of a caught error, for showing beside the thing that failed. */
export const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
