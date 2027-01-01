/**
 * The Cloudflare token between its check and the install, which hands it to the person's own server.
 * It is only ever in memory here: never in a store, never in the saved setup, and never logged.
 */
export interface HeldToken {
  has: () => boolean;
  read: () => string;
  keep: (value: string) => void;
  forget: () => void;
}

export function holdToken(): HeldToken {
  let token = "";
  return {
    has: () => token !== "",
    read: () => token,
    keep: (value) => {
      token = value;
    },
    forget: () => {
      token = "";
    },
  };
}
