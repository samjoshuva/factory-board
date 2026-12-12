import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import "./index.css";
import { openLinksInBrowser } from "@/lib/externalLinks";

openLinksInBrowser();
// No browser menu (Back, Reload, Inspect) on right click anywhere in the app.
document.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
