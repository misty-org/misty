import "@app/styles/styles.css";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { BuddyRichCard } from "@misty-ui/desktop";
import { safeDiagram } from "@misty/core/markdown/diagramSource";
import {
  buddyAPI,
  type BuddyRichCardPayload,
  type BuddyRichCardSnapshot,
  type Scene3dObject,
  type Scene3dSpec,
} from "@features/agents/buddy/buddyApi";
import { buddyControls, type BuddySnapshot } from "@features/agents/buddy/buddyControlsHelpers";
import { applyCachedAppTheme } from "@features/settings";

document.documentElement.dataset.view = "rich-card";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

/** Lazy-loaded Mermaid diagram renderer (supports optional Excalidraw-inspired sketch look). */
function MermaidView({ code, sketch }: { code: string; sketch: boolean }) {
  const [svg, setSvg] = useState<string>("");
  const [err, setErr] = useState<string>("");

  useEffect(() => {
    let alive = true;
    setErr("");
    // An agent wrote it, and a picture or style in it would be fetched from the web.
    const safe = safeDiagram(code).code;
    if (safe === undefined) {
      setErr("Misty didn’t draw this, because it could load something from the web.");
      return;
    }
    void (async () => {
      try {
        const mermaidMod = await import("mermaid");
        const mermaid = mermaidMod.default;
        mermaid.initialize({
          startOnLoad: false,
          securityLevel: "strict",
          theme: "dark",
          look: sketch ? "handDrawn" : "classic",
        });
        const id = `buddy-mermaid-${Math.random().toString(36).slice(2)}`;
        const result = await mermaid.render(id, safe);
        if (alive) setSvg(result.svg);
      } catch (e) {
        if (alive) setErr(e instanceof Error ? e.message : String(e));
      }
    })();
    return () => {
      alive = false;
    };
  }, [code, sketch]);

  if (err) {
    return (
      <div className="p-4 text-caption text-tone-red whitespace-pre-wrap">Diagram error: {err}</div>
    );
  }
  return (
    <div
      className="flex h-full w-full items-center justify-center p-4 [&>svg]:max-h-full [&>svg]:max-w-full"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

/** Lazy-loaded interactive Three.js Scene Spec renderer (zero arbitrary JS eval). */
function Scene3dView({
  spec,
  explode,
  onSelectPart,
}: {
  spec: Scene3dSpec;
  explode: number;
  onSelectPart: (part: { id: string; label: string; description?: string } | null) => void;
}) {
  const mountRef = useRef<HTMLDivElement>(null);
  const explodeRef = useRef(explode);
  explodeRef.current = explode;

  useEffect(() => {
    const host = mountRef.current;
    if (!host) return;
    let disposed = false;
    let rafId = 0;
    let cleanup: (() => void) | null = null;

    void (async () => {
      const THREE = await import("three");
      const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
      if (disposed || !host) return;

      const width = host.clientWidth || 480;
      const height = host.clientHeight || 320;
      const scene = new THREE.Scene();

      const camera = new THREE.PerspectiveCamera(45, width / height, 0.1, 100);
      camera.position.set(spec.camera[0], spec.camera[1], spec.camera[2]);

      const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setSize(width, height);
      host.innerHTML = "";
      host.appendChild(renderer.domElement);

      const controls = new OrbitControls(camera, renderer.domElement);
      controls.enableDamping = true;
      controls.autoRotate = Boolean(spec.autoRotate);
      controls.autoRotateSpeed = 1.4;

      // Balanced studio lighting.
      scene.add(new THREE.AmbientLight(0xffffff, 0.75));
      const key = new THREE.DirectionalLight(0xffffff, 1.4);
      key.position.set(6, 9, 7);
      scene.add(key);
      const rim = new THREE.DirectionalLight(0x93c5fd, 0.55);
      rim.position.set(-5, -4, -6);
      scene.add(rim);

      const group = new THREE.Group();
      scene.add(group);

      const meshes: {
        mesh: InstanceType<typeof THREE.Mesh>;
        basePos: [number, number, number];
        obj: Scene3dObject;
      }[] = [];

      const buildGeom = (shape: Scene3dObject["shape"]) => {
        switch (shape.type) {
          case "box":
            return new THREE.BoxGeometry(shape.size[0], shape.size[1], shape.size[2]);
          case "sphere":
            return new THREE.SphereGeometry(shape.radius, 32, 24);
          case "cylinder":
            return new THREE.CylinderGeometry(
              shape.radius_top,
              shape.radius_bottom,
              shape.height,
              32,
            );
          case "cone":
            return new THREE.ConeGeometry(shape.radius, shape.height, 32);
          case "torus":
            return new THREE.TorusGeometry(shape.radius, shape.tube, 20, 48);
          case "plane":
            return new THREE.PlaneGeometry(shape.width, shape.height);
          case "tube": {
            const curve = new THREE.CatmullRomCurve3(
              shape.points.map(([px, py, pz]) => new THREE.Vector3(px, py, pz)),
            );
            return new THREE.TubeGeometry(curve, 32, shape.radius, 12, false);
          }
        }
      };

      for (const obj of spec.objects) {
        const mat = new THREE.MeshStandardMaterial({
          color: new THREE.Color(obj.color),
          metalness: obj.metalness ?? 0.35,
          roughness: obj.roughness ?? 0.4,
          transparent: (obj.opacity ?? 1) < 0.99,
          opacity: obj.opacity ?? 1,
          wireframe: Boolean(obj.wireframe),
        });
        const mesh = new THREE.Mesh(buildGeom(obj.shape), mat);
        mesh.position.set(obj.position[0], obj.position[1], obj.position[2]);
        mesh.rotation.set(obj.rotation[0], obj.rotation[1], obj.rotation[2]);
        mesh.scale.set(obj.scale[0], obj.scale[1], obj.scale[2]);
        mesh.userData = { part: obj };
        group.add(mesh);
        meshes.push({ mesh, basePos: [...obj.position], obj });
      }

      const raycaster = new THREE.Raycaster();
      const pointer = new THREE.Vector2();
      let downPos = { x: 0, y: 0 };
      let highlighted: InstanceType<typeof THREE.Mesh> | null = null;

      const onPointerDown = (e: PointerEvent) => {
        downPos = { x: e.clientX, y: e.clientY };
      };
      const onPointerUp = (e: PointerEvent) => {
        // Only treat click (not orbit drag) as part selection.
        if (Math.hypot(e.clientX - downPos.x, e.clientY - downPos.y) > 6) return;
        const rect = renderer.domElement.getBoundingClientRect();
        pointer.x = ((e.clientX - rect.left) / rect.width) * 2 - 1;
        pointer.y = -((e.clientY - rect.top) / rect.height) * 2 + 1;
        raycaster.setFromCamera(pointer, camera);
        const hits = raycaster.intersectObjects(meshes.map((m) => m.mesh));
        if (highlighted) {
          (highlighted.material as InstanceType<typeof THREE.MeshStandardMaterial>).emissive.setHex(
            0x000000,
          );
          highlighted = null;
        }
        const hit = hits[0]?.object as InstanceType<typeof THREE.Mesh> | undefined;
        if (hit?.userData?.part) {
          highlighted = hit;
          (hit.material as InstanceType<typeof THREE.MeshStandardMaterial>).emissive.setHex(
            0x1d4ed8,
          );
          const part = hit.userData.part as Scene3dObject;
          onSelectPart({ id: part.id, label: part.label, description: part.description });
        } else {
          onSelectPart(null);
        }
      };

      renderer.domElement.addEventListener("pointerdown", onPointerDown);
      renderer.domElement.addEventListener("pointerup", onPointerUp);

      const onResize = () => {
        if (!host) return;
        const w = host.clientWidth || 480;
        const h = host.clientHeight || 320;
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h);
      };
      const ro = new ResizeObserver(onResize);
      ro.observe(host);

      const clock = new THREE.Clock();
      const animate = () => {
        if (disposed) return;
        const dt = clock.getDelta();
        const t = explodeRef.current;
        for (const entry of meshes) {
          const [ex, ey, ez] = entry.obj.explodeOffset ?? [0, 0, 0];
          entry.mesh.position.set(
            entry.basePos[0] + ex * t,
            entry.basePos[1] + ey * t,
            entry.basePos[2] + ez * t,
          );
          if (entry.obj.spinY) {
            entry.mesh.rotation.y += entry.obj.spinY * dt;
          }
        }
        controls.update();
        renderer.render(scene, camera);
        rafId = requestAnimationFrame(animate);
      };
      animate();

      cleanup = () => {
        cancelAnimationFrame(rafId);
        ro.disconnect();
        renderer.domElement.removeEventListener("pointerdown", onPointerDown);
        renderer.domElement.removeEventListener("pointerup", onPointerUp);
        controls.dispose();
        renderer.dispose();
      };
    })();

    return () => {
      disposed = true;
      cleanup?.();
    };
  }, [spec, onSelectPart]);

  return <div ref={mountRef} className="h-full w-full min-h-64" />;
}

function RichCardApp() {
  const [payload, setPayload] = useState<BuddyRichCardPayload | null>(null);
  const [buddyName, setBuddyName] = useState<string | undefined>();
  const [sketch, setSketch] = useState(false);
  const [copied, setCopied] = useState(false);
  const [explode, setExplode] = useState(0);
  const [selectedPart, setSelectedPart] = useState<{
    id: string;
    label: string;
    description?: string;
  } | null>(null);

  const applyPayload = useCallback((next: BuddyRichCardPayload | null) => {
    setPayload(next);
    setSelectedPart(null);
    setExplode(0);
    if (next?.kind === "diagram") {
      setSketch(Boolean(next.sketch));
    }
  }, []);

  useEffect(() => {
    let active = true;
    void buddyAPI
      .cardSnapshot()
      .then((snap) => {
        if (active) applyPayload(snap.payload);
      })
      .catch(() => undefined);

    void buddyControls
      .state()
      .then((snap) => {
        if (active) setBuddyName(snap.name || undefined);
      })
      .catch(() => undefined);

    const unlistenState = listen<BuddySnapshot>("misty://buddy-state", (event) => {
      if (active) setBuddyName(event.payload.name || undefined);
    });

    const unlisten = listen<BuddyRichCardSnapshot>("misty://buddy-card", (event) => {
      if (active) applyPayload(event.payload.payload);
    });

    return () => {
      active = false;
      void unlisten.then((stop) => stop()).catch(() => undefined);
      void unlistenState.then((stop) => stop()).catch(() => undefined);
    };
  }, [applyPayload]);

  const handleDragStart = (event: React.MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    void getCurrentWindow()
      .startDragging()
      .catch(() => undefined);
  };

  const handleCopy = () => {
    if (!payload) return;
    const text = payload.kind === "diagram" ? payload.mermaid : payload.title;
    void navigator.clipboard?.writeText(text).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    });
  };

  const handleClose = () => {
    void buddyAPI.cardDismiss().catch(() => undefined);
  };

  if (!payload) return null;

  return (
    <BuddyRichCard
      kind={payload.kind}
      title={payload.title}
      caption={payload.caption}
      sketch={payload.kind === "diagram" ? sketch : undefined}
      onToggleSketch={payload.kind === "diagram" ? () => setSketch((s) => !s) : undefined}
      onCopy={handleCopy}
      copied={copied}
      explodeEnabled={payload.kind === "scene3d" && Boolean(payload.spec.explodeEnabled)}
      explodeValue={explode}
      onExplodeChange={setExplode}
      selectedPart={selectedPart}
      onAskPart={(part) => {
        void buddyAPI.cardAskPart(part.label, part.description).catch(() => undefined);
      }}
      buddyName={buddyName}
      onDragHandleMouseDown={handleDragStart}
      onClose={handleClose}
    >
      {payload.kind === "diagram" ? <MermaidView code={payload.mermaid} sketch={sketch} /> : null}
      {payload.kind === "image" ? (
        <div className="flex h-full w-full items-center justify-center p-3">
          <img
            src={payload.dataUrl}
            alt={payload.title}
            className="max-h-full max-w-full rounded-lg object-contain shadow-md"
          />
        </div>
      ) : null}
      {payload.kind === "scene3d" ? (
        <Scene3dView spec={payload.spec} explode={explode} onSelectPart={setSelectedPart} />
      ) : null}
    </BuddyRichCard>
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<RichCardApp />);
}
