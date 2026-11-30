import { createRoot } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { App } from "@/app/app";
import { DetachedDiffWindow } from "@/features/workbench/diff";
import "@/app/styles/index.css";

const root = document.getElementById("root");
if (!root) throw new Error("Bushlark requires a root element.");

const detachedDiff = isTauri() && getCurrentWindow().label === "diff";
createRoot(root).render(detachedDiff ? <DetachedDiffWindow /> : <App />);
