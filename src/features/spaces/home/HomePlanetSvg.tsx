import { useEffect, useRef, useState } from "react";
import { Pressable, Text } from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces";
import type { CoreAppearance, CoreColorTheme, CoreShape } from "./home_api";
import cloud2d from "./assets/core_2d_cloud.png";
import squircle2d from "./assets/core_2d_squircle.png";
import cone2d from "./assets/core_2d_cone.png";
import orb2d from "./assets/core_2d_orb.png";
import blob2d from "./assets/core_2d_blob.png";
import brainIcon from "./assets/core_icon_brain.png";
import voiceIcon from "./assets/core_icon_voice.png";
import memoryIcon from "./assets/core_icon_memory.png";
import skillsIcon from "./assets/core_icon_skills.png";

export type CoreLayerId = "core" | "brain" | "voice" | "memory" | "skills";

export const spriteByShape: Record<CoreShape, string> = {
  cloud: cloud2d,
  squircle: squircle2d,
  cone: cone2d,
  circle: orb2d,
  blob: blob2d,
};

const buddySprites = [blob2d, squircle2d, cone2d, orb2d];

export const hueShiftByColor: Record<CoreColorTheme, string> = {
  blue: "",
  violet: "hue-rotate-60",
  green: "-hue-rotate-30",
  amber: "hue-rotate-180",
  pink: "hue-rotate-90",
};

export function CorePlanetSvg({
  appearance,
  coreName,
  llmModel,
  speechLabel,
  memoryCount,
  skillCount,
  agentChannels,
  onSelectLayer,
  onOpenChannel,
}: {
  appearance: CoreAppearance;
  coreName: string;
  llmModel: string;
  speechLabel: string;
  memoryCount: number;
  skillCount: number;
  agentChannels: SpaceConversation[];
  onSelectLayer: (layer: CoreLayerId) => void;
  onOpenChannel: (channelId: string) => void;
}) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState({ width: 920, height: 640 });
  const [orbit, setOrbit] = useState({ innerAngle: 0, outerAngle: 0.6 });
  const [innerPaused, setInnerPaused] = useState(false);
  const [outerPaused, setOuterPaused] = useState(false);

  const innerPausedRef = useRef(innerPaused);
  innerPausedRef.current = innerPaused;
  const outerPausedRef = useRef(outerPaused);
  outerPausedRef.current = outerPaused;

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        setSize({ width: rect.width, height: rect.height });
      }
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    let rafId = 0;
    let last = performance.now();

    const step = (now: number) => {
      const dt = Math.min((now - last) / 1000, 0.05);
      last = now;

      setOrbit((prev) => ({
        innerAngle: innerPausedRef.current
          ? prev.innerAngle
          : (prev.innerAngle + dt * 0.11) % (Math.PI * 2),
        outerAngle: outerPausedRef.current
          ? prev.outerAngle
          : (prev.outerAngle - dt * 0.075 + Math.PI * 2) % (Math.PI * 2),
      }));

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const shape: CoreShape = appearance.shape ?? "cloud";
  const heroSrc = spriteByShape[shape] ?? cloud2d;
  const tintClass = shape === "cloud" ? (hueShiftByColor[appearance.color] ?? "") : "";

  const compact = size.width < 520;
  const maxOuterRx = Math.max(compact ? 88 : 160, size.width / 2 - (compact ? 64 : 72));
  const maxOuterRy = Math.max(compact ? 72 : 120, size.height / 2 - (compact ? 76 : 68));
  const outerRx = Math.min(size.width * 0.41, 460, maxOuterRx);
  const outerRy = Math.min(size.height * 0.36, 300, maxOuterRy);
  const innerRx = Math.min(size.width * 0.27, 300, outerRx * (compact ? 0.72 : 0.68));
  const innerRy = Math.min(size.height * 0.24, 200, outerRy * (compact ? 0.72 : 0.68));

  const { innerAngle, outerAngle } = orbit;

  const features: {
    id: CoreLayerId;
    label: string;
    detail: string;
    src: string;
    offset: number;
  }[] = [
    { id: "brain", label: "Brain", detail: llmModel, src: brainIcon, offset: -Math.PI / 2 },
    { id: "voice", label: "Voice", detail: speechLabel, src: voiceIcon, offset: 0 },
    {
      id: "memory",
      label: "Memory",
      detail: memoryCount === 0 ? "Add" : `${memoryCount}`,
      src: memoryIcon,
      offset: Math.PI / 2,
    },
    { id: "skills", label: "Skills", detail: `${skillCount}`, src: skillsIcon, offset: Math.PI },
  ];

  const orbitingAgents = agentChannels.slice(0, 8);

  return (
    <div
      ref={containerRef}
      className="relative flex h-full w-full items-center justify-center overflow-hidden select-none"
    >
      <svg
        width={size.width}
        height={size.height}
        viewBox={`${-size.width / 2} ${-size.height / 2} ${size.width} ${size.height}`}
        className="pointer-events-none absolute inset-0"
        aria-hidden="true"
      >
        <ellipse
          cx="0"
          cy="0"
          rx={innerRx}
          ry={innerRy}
          fill="none"
          stroke="var(--misty-theme-border-strong)"
          strokeWidth="1"
          strokeDasharray="4 7"
          opacity="0.55"
        />
        <ellipse
          cx="0"
          cy="0"
          rx={outerRx}
          ry={outerRy}
          fill="none"
          stroke="var(--misty-theme-border)"
          strokeWidth="1"
          opacity="0.45"
        />
      </svg>

      {orbitingAgents.map((channel, idx) => {
        const angle = outerAngle + (idx / Math.max(orbitingAgents.length, 1)) * Math.PI * 2;
        const x = Math.cos(angle) * outerRx;
        const y = Math.sin(angle) * outerRy;
        return (
          <div
            key={channel.id}
            style={{ transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0)` }}
            className="absolute"
          >
            <Pressable
              onMouseEnter={() => setOuterPaused(true)}
              onMouseLeave={() => setOuterPaused(false)}
              onClick={() => onOpenChannel(channel.id)}
              className="flex flex-col items-center transition-transform hover:scale-110"
            >
              <img
                src={buddySprites[idx % buddySprites.length]}
                alt={channel.title}
                draggable={false}
                className={compact ? "h-16 w-16 object-contain" : "h-24 w-24 object-contain"}
              />
              <Text size="caption" tone="bright">
                {`#${channel.title}`}
              </Text>
            </Pressable>
          </div>
        );
      })}

      {features.map((feat) => {
        const angle = innerAngle + feat.offset;
        const x = Math.cos(angle) * innerRx;
        const y = Math.sin(angle) * innerRy;
        return (
          <div
            key={feat.id}
            style={{ transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0)` }}
            className="absolute"
          >
            <Pressable
              onMouseEnter={() => setInnerPaused(true)}
              onMouseLeave={() => setInnerPaused(false)}
              onClick={() => onSelectLayer(feat.id)}
              className="flex flex-col items-center transition-transform hover:scale-110"
            >
              <img
                src={feat.src}
                alt={feat.label}
                draggable={false}
                className={compact ? "h-14 w-14 object-contain" : "h-20 w-20 object-contain"}
              />
              <Text size="caption" tone="bright">
                {feat.label}
              </Text>
              <Text size="micro" tone="muted">
                {feat.detail}
              </Text>
            </Pressable>
          </div>
        );
      })}

      <Pressable
        onClick={() => onSelectLayer("core")}
        className="relative flex flex-col items-center transition-transform hover:scale-105"
      >
        <img
          src={heroSrc}
          alt={coreName}
          draggable={false}
          className={`${compact ? "h-32 w-32" : "h-44 w-44"} object-contain ${tintClass}`}
        />
      </Pressable>
    </div>
  );
}
