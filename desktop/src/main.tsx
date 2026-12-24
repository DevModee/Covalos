import { createRoot } from "react-dom/client";
import "./styles/base.css";
import "./styles/refine.css";
import "./styles/controls.css";
import "./styles/motion.css";
import "./styles/luma.css";
import "./styles/shell.css";
import "./styles/chat.css";
import "./styles/presence.css";
import "./styles/models.css";
import "./styles/refs.css";
import "./styles/code.css";
import { App } from "./App";
import { start } from "./store";

createRoot(document.getElementById("root") as HTMLElement).render(<App />);
void start();
