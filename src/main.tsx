import React from "react";
import ReactDOM from "react-dom/client";
import { FluentProvider } from "@fluentui/react-components";
import { theme } from "./theme";
import App from "./App";
import { ErrorBoundary } from "./ErrorBoundary";
import "./styles.css";

// block the browser's own context menu outside our custom menus and text fields
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (t.tagName !== "INPUT" && t.tagName !== "TEXTAREA" && !t.closest(".md")) e.preventDefault();
});

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <FluentProvider theme={theme} style={{ height: "100%", background: "transparent" }}>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </FluentProvider>
  </React.StrictMode>,
);
