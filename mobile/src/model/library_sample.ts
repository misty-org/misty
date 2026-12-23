import flow from "../../assets/samples/checkout-flow.canvas";
import sketch from "../../assets/samples/homepage-sketch.excalidraw";
import postage from "../../assets/samples/december-postage.pdf";
import review from "../../assets/samples/launch-review.pptx";
import order from "../../assets/samples/order-20391.json.txt";
import notes from "../../assets/samples/release-notes.md";
import requests from "../../assets/samples/restock-requests.csv";
import returns from "../../assets/samples/returns-policy.docx";
import ridge from "../../assets/samples/ridge-walk.docx";
import sizes from "../../assets/samples/size-guide.docx";
import blankets from "../../assets/samples/blanket-close-ups.mp4";
import planBefore from "../../assets/samples/winter-launch-plan-1.docx";
import plan from "../../assets/samples/winter-launch-plan.docx";
import palette from "../../assets/samples/winter-palette.jpg";
import stock from "../../assets/samples/winter-stock.xlsx";
import type { LibraryFile } from "./library_types";

// Invented content for designing the screens. Delete this file when the real client lands.

const ago = (hours: number) => Date.now() - hours * 3_600_000;

export const files: LibraryFile[] = [
  {
    id: "plan", spaceId: "harbor", name: "Winter launch plan.docx", projectId: "win", createdBy: "ana",
    versions: [
      { version: 1, size: 10_958, savedBy: "ana", at: ago(172), source: planBefore },
      { version: 2, size: 11_170, savedBy: "lena", at: ago(2), source: plan },
    ],
  },
  { id: "stock", spaceId: "harbor", name: "Winter stock.xlsx", projectId: "win", createdBy: "marcus", versions: [{ version: 1, size: 9_402, savedBy: "marcus", at: ago(5), source: stock }] },
  { id: "review", spaceId: "harbor", name: "Launch review.pptx", projectId: "win", createdBy: "lena", versions: [{ version: 1, size: 125_761, savedBy: "lena", at: ago(20), source: review }] },
  { id: "notes", spaceId: "harbor", name: "Release notes.md", projectId: "sto", createdBy: "me", versions: [{ version: 1, size: 390, savedBy: "me", at: ago(23), source: notes }] },
  { id: "postage", spaceId: "harbor", name: "December postage.pdf", createdBy: "priya", versions: [{ version: 1, size: 35_580, savedBy: "priya", at: ago(28), source: postage }] },
  { id: "blankets", spaceId: "harbor", name: "Blanket close-ups.mp4", projectId: "win", createdBy: "lena", versions: [{ version: 1, size: 113_417, savedBy: "lena", at: ago(50), source: blankets }] },
  { id: "palette", spaceId: "harbor", name: "Winter palette.jpg", projectId: "win", createdBy: "theo", versions: [{ version: 1, size: 152_996, savedBy: "theo", at: ago(74), source: palette }] },
  { id: "order", spaceId: "harbor", name: "order-20391.json", projectId: "ord", createdBy: "theo", versions: [{ version: 1, size: 391, savedBy: "theo", at: ago(95), source: order }] },
  { id: "requests", spaceId: "harbor", name: "Restock requests.csv", createdBy: "marcus", versions: [{ version: 1, size: 2_609, savedBy: "marcus", at: ago(99), source: requests }] },
  { id: "flow", spaceId: "harbor", name: "Checkout flow.canvas", projectId: "sto", createdBy: "ana", versions: [{ version: 1, size: 2_457, savedBy: "ana", at: ago(140), source: flow }] },
  { id: "sketch", spaceId: "harbor", name: "Homepage sketch.excalidraw", projectId: "sto", createdBy: "ana", versions: [{ version: 1, size: 11846, savedBy: "ana", at: ago(150), source: sketch }] },
  { id: "returns", spaceId: "harbor", name: "Returns policy.docx", createdBy: "priya", versions: [{ version: 1, size: 10_265, savedBy: "priya", at: ago(220), source: returns }] },
  { id: "sizes", spaceId: "harbor", name: "Size guide.docx", projectId: "sto", createdBy: "me", versions: [{ version: 1, size: 10_224, savedBy: "me", at: ago(290), source: sizes }] },
  { id: "ridge", spaceId: "trail", name: "Ridge walk.docx", projectId: "rdg", createdBy: "sam", versions: [{ version: 1, size: 9_821, savedBy: "sam", at: ago(30), source: ridge }] },
];
