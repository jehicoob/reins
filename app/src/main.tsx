// Punto de entrada de la interfaz.

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Root } from "./Root";
import "./styles/brand.css";
import "./styles/theme.css";
import "./styles/tokens.css";
import "./styles/app.css";
import "./styles/lienzo.css";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Root />
    </StrictMode>,
  );
}
