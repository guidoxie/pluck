import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { currentWindow } from "./services/desktop";
import "./App.css";

const root = document.getElementById("root");
if (!root) throw new Error("Missing root element");

const label = currentWindow();
ReactDOM.createRoot(root).render(
  <React.StrictMode>
    <App label={label} />
  </React.StrictMode>,
);
