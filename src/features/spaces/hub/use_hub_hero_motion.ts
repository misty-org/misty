import { useEffect, useRef } from "react";

export function useHubHeroMotion() {
  const heroImgRef = useRef<HTMLImageElement | null>(null);
  // Smooth, GPU-only gentle float for Core's hero sprite (respects reduced motion).
  useEffect(() => {
    if (
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const t = (now - start) / 1000;
      const y = Math.sin(t * 1.6) * 5;
      const scale = 1 + Math.sin(t * 1.6 - 0.6) * 0.014;
      if (heroImgRef.current) {
        heroImgRef.current.style.transform = `translate3d(0, ${y.toFixed(2)}px, 0) scale(${scale.toFixed(4)})`;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  return heroImgRef;
}
