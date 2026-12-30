import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import { App } from "./App";
import { MiniGraphApp } from "./components/MiniGraphApp";

const rootEl = document.getElementById("root");
if (rootEl) {
  const isMini = new URLSearchParams(window.location.search).get("view") === "mini";
  createRoot(rootEl).render(
    <StrictMode>
      {isMini ? <MiniGraphApp /> : <App />}
    </StrictMode>,
  );
}
