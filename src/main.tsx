import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createHashRouter, RouterProvider } from "react-router-dom";
import { EditProtection } from "./EditProtection";
import { App } from "./App";
import "./styles.css";

const router = createHashRouter([{ path: "*", element: <EditProtection><App /></EditProtection> }]);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <RouterProvider router={router} />
  </StrictMode>,
);
