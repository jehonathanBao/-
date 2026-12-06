import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import App from "./App.jsx";
import PageErrorBoundary from "./components/PageErrorBoundary.jsx";
import PageShellSkeleton from "./components/PageShellSkeleton.jsx";
import "./index.css";
import "./styles/control-room.css";
import "./styles/silver-console.css";
import "./styles/pressure-field.css";
import "./styles/data-stream.css";

const rootElement = document.getElementById("root");

ReactDOM.createRoot(rootElement).render(
  <React.StrictMode>
    <BrowserRouter>
      <PageErrorBoundary>
        <React.Suspense fallback={<PageShellSkeleton />}>
          <App />
        </React.Suspense>
      </PageErrorBoundary>
    </BrowserRouter>
  </React.StrictMode>,
);

window.__toxicOrderMonitorMarkBooted?.();
