import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../styles/tokens.css";
import "./wheel.css";
import { Wheel } from "./wheel";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Wheel />
    </StrictMode>,
  );
}
