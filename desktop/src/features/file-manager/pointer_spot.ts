const spot = { x: 0, y: 0 };
let following = false;

function follow() {
  if (following || typeof document === "undefined") return;
  following = true;
  const keep = (event: MouseEvent) => {
    spot.x = event.clientX;
    spot.y = event.clientY;
  };
  document.addEventListener("pointerdown", keep, true);
  document.addEventListener("contextmenu", keep, true);
}

export function lastPointer() {
  follow();
  return { ...spot };
}

follow();
