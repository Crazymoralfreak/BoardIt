import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { tameContextMenu } from "./app/theme";
import { runSmoke, watchErrors } from "./smoke";

watchErrors();
tameContextMenu();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

// `BoardIt --smoke-test` (CI): check the rendered app and report. A no-op otherwise.
void runSmoke();
