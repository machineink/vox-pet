import "@mantine/core/styles.css";
import { createRoot } from "react-dom/client";
import { MantineProvider } from "@mantine/core";
import { loadRules } from "./rules";
import { App } from "./App";

await loadRules();
createRoot(document.getElementById("root")!).render(
  <MantineProvider defaultColorScheme="auto">
    <App />
  </MantineProvider>,
);

if ("serviceWorker" in navigator && location.hostname !== "localhost" && location.hostname !== "127.0.0.1") {
  void navigator.serviceWorker.register("/sw.js");
}
