(active, tone) => {
    const id = "misty-agent-ring";
    const existing = document.getElementById(id);
    if (!active) {
        existing?.remove();
        return;
    }
    const color = /^\d{1,3},\d{1,3},\d{1,3}$/.test(tone || "") ? tone : "111,155,230";
    const glow = `inset 0 0 0 2px rgb(${color}), inset 0 0 18px 4px rgba(${color},.75), inset 0 0 70px 18px rgba(${color},.45)`;
    if (existing) {
        existing.style.setProperty("box-shadow", glow, "important");
        return;
    }
    const ring = document.createElement("div");
    ring.id = id;
    ring.setAttribute("aria-hidden", "true");
    const style = ring.style;
    style.setProperty("position", "fixed", "important");
    style.setProperty("inset", "0", "important");
    style.setProperty("pointer-events", "none", "important");
    style.setProperty("z-index", "2147483647", "important");
    style.setProperty("box-shadow", glow, "important");
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
        const pulse = ring.animate([{ opacity: 0.25 }, { opacity: 1 }, { opacity: 0.25 }], { duration: 2000, iterations: Infinity, easing: "ease-in-out" });
        if (document.timeline && typeof document.timeline.currentTime === "number") {
            pulse.startTime = document.timeline.currentTime - (Date.now() % 2000);
        }
    }
    (document.body || document.documentElement).appendChild(ring);
}