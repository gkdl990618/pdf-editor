import React from "react";
import ReactDOM from "react-dom/client";
import { FluentProvider } from "@fluentui/react-components";
import { makeTheme, applyTheme } from "./theme";
import { useApp } from "./store";
import App from "./App";
import { ErrorBoundary } from "./ErrorBoundary";
import "./styles.css";

// block the browser's own context menu outside our custom menus and text fields
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (t.tagName !== "INPUT" && t.tagName !== "TEXTAREA" && !t.closest(".md")) e.preventDefault();
});

function Root() {
  const themeId = useApp((s) => s.settings.theme);
  const theme = React.useMemo(() => makeTheme(themeId), [themeId]);
  React.useLayoutEffect(() => applyTheme(themeId), [themeId]);
  return (
    <FluentProvider theme={theme} style={{ height: "100%", background: "transparent" }}>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </FluentProvider>
  );
}

applyTheme(undefined);
ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);
