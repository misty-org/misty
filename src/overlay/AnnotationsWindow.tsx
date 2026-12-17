import "@/styles/styles.css";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { ScreenAnnotationLayer, type ScreenAnnotationItem } from "@misty/ui";
import {
  desktopCopilotAPI,
  type ScreenAnnotationsSnapshot,
} from "@/features/computer-use/computer_use_attachment";
import { applyCachedAppTheme } from "@/features/settings";

document.documentElement.dataset.view = "annotations";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

function AnnotationsApp() {
  const [items, setItems] = useState<ScreenAnnotationItem[]>([]);

  useEffect(() => {
    let active = true;
    void desktopCopilotAPI
      .annotationsSnapshot()
      .then((snap) => {
        if (active) setItems(snap.items);
      })
      .catch(() => undefined);

    const unlisten = listen<ScreenAnnotationsSnapshot>("misty://computer-annotations", (event) => {
      if (active) setItems(event.payload.items ?? []);
    });

    return () => {
      active = false;
      void unlisten.then((stop) => stop()).catch(() => undefined);
    };
  }, []);

  return <ScreenAnnotationLayer items={items} />;
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<AnnotationsApp />);
}
