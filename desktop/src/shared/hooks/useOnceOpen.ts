import { useState } from "react";

/** True from the first time `open` is, so a window loads when it is needed and still closes smoothly. */
export function useOnceOpen(open: boolean): boolean {
  const [opened, setOpened] = useState(open);
  if (open && !opened) setOpened(true);
  return opened || open;
}
