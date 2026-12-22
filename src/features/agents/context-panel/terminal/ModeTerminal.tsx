import { lazy } from "react";
import { openLinkedTerminal, openScratchTerminal } from "./mode_launch";

const PairedTerminal = lazy(() => import("./PairedTerminal"));
export { openLinkedTerminal, openScratchTerminal };
