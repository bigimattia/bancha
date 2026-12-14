const invoke = window.__TAURI__.core.invoke;
const controls = Object.fromEntries(["screen", "sleep", "stop", "error", "status"]
  .map(id => [id, document.getElementById(id)]));
let current = {screen:0, sleep:0};
let ready = false;
let busy = false;

function render() {
  for (const key of ["screen", "sleep"]) {
    controls[key].checked = current[key] > 0;
    controls[key].disabled = !ready || busy;
  }
  controls.stop.disabled = !ready || busy || !(current.screen || current.sleep);
  controls.status.textContent = busy ? "Aggiornamento…"
    : !ready ? "Servizio non disponibile"
    : current.screen === 2 || current.sleep === 2
      ? [current.screen === 2 && "Schermo", current.sleep === 2 && "Sospensione"]
          .filter(Boolean).join(" e ") + ": richiesta inviata, effetto non confermato"
    : current.screen && current.sleep ? "Entrambe le inibizioni attive"
    : current.screen ? "Inibizione schermo attiva" : current.sleep ? "Inibizione sospensione attiva"
    : "Nessuna inibizione attiva";
}
function showError(message) {
  controls.error.textContent = message;
  controls.error.hidden = !message;
}
let reading = false;
let revision = 0;
async function sync() {
  if (busy || reading || document.hidden) return;
  reading = true;
  const started = revision;
  try {
    const next = await invoke("state");
    if (!busy && started === revision) { if (!ready) showError(""); ready = true; current = next; render(); }
  } catch (error) {
    if (!busy && started === revision) { ready = false; showError(String(error)); render(); }
  } finally { reading = false; }
}
async function run(command, args) {
  if (busy || !ready) return;
  revision += 1;
  busy = true;
  showError("");
  render();
  try { current = await invoke(command, args); }
  catch (error) { showError(String(error)); }
  finally { busy = false; render(); }
}
for (const mode of ["screen", "sleep"]) {
  controls[mode].addEventListener("change", (event) => run("toggle", {mode, enabled:event.target.checked}));
}
controls.stop.addEventListener("click", () => run("disable_all"));
document.addEventListener("visibilitychange", sync);
setInterval(sync, 1500);
sync();
