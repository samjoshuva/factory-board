export const isMac = navigator.userAgent.includes("Mac OS X");

/** A shortcut with the system's main modifier, as it reads on the keyboard. The handlers take either. */
export const withMod = (key: string) => (isMac ? `\u2318${key}` : `Ctrl ${key}`);

export const modKey = isMac ? "\u2318" : "Ctrl";
