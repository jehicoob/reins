// Punto de entrada de la interfaz.

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { setLang } from "./i18n";
import { applyStoredZoom, windowLanguage } from "./window";
import "./styles/brand.css";
import "./styles/theme.css";
import "./styles/tokens.css";
import "./styles/app.css";
import "./styles/lienzo.css";

async function start(root: HTMLElement) {
  applyStoredZoom();
  const choice = await windowLanguage.get().catch(() => null);
  setLang(choice?.effective ?? (navigator.language.startsWith("es") ? "es" : "en"));
  // Después de fijar el idioma: las constantes de los módulos llevan textos.
  const { Root } = await import("./Root");
  createRoot(root).render(
    <StrictMode>
      <Root />
    </StrictMode>,
  );
}

const root = document.getElementById("root");
if (root) void start(root);
