import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/ibm-plex-sans/700.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";

const target = document.getElementById("app")!;

function renderCrashScreen(errText: string) {
  const safe = errText.replace(/[<>&"]/g, (ch) => ({ "<": "&lt;", ">": "&gt;", "&": "&amp;", "\"": "&quot;" }[ch] ?? ch));
  target.innerHTML = `
    <div style="min-height:100vh;display:flex;align-items:center;justify-content:center;background:#131614;color:#e4e6e0;font-family:'IBM Plex Sans','Segoe UI',sans-serif;padding:24px;">
      <div style="max-width:560px;width:100%;background:#191d1a;border:1px solid #39433c;border-radius:10px;padding:24px;display:flex;flex-direction:column;gap:14px;">
        <h2 style="margin:0;font-size:18px;font-weight:600;">Unexpected interface error</h2>
        <pre style="margin:0;padding:12px;background:#131614;border:1px solid #2b322d;border-radius:6px;overflow:auto;max-height:220px;font-size:12px;color:#ed9690;white-space:pre-wrap;">${safe}</pre>
        <div style="display:flex;gap:8px;flex-wrap:wrap;">
          <button id="crash-reload" style="padding:8px 14px;border-radius:4px;border:0;background:#d69e4a;color:#17140d;font-weight:600;cursor:pointer;">Reload</button>
          <button id="crash-copy" style="padding:8px 14px;border-radius:4px;border:1px solid #39433c;background:#202521;color:#e4e6e0;cursor:pointer;">Copy report</button>
        </div>
      </div>
    </div>
  `;
  document.getElementById("crash-reload")?.addEventListener("click", () => window.location.reload());
  document.getElementById("crash-copy")?.addEventListener("click", () => {
    navigator.clipboard?.writeText(errText).catch(() => {});
  });
}

window.addEventListener("error", (event) => {
  const msg = String(event.error?.message ?? event.message ?? "");
  if (!event.error || msg.includes("ResizeObserver")) return;
  renderCrashScreen(String(event.error?.stack ?? msg));
});

window.addEventListener("unhandledrejection", (event) => {
  if (event.reason && String(event.reason).toLowerCase().includes("syntaxerror")) {
    renderCrashScreen(String(event.reason?.stack ?? event.reason));
  }
});

const app = mount(App, { target });

export default app;
