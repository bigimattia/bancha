const invoke = window.__TAURI__.core.invoke;
const controls = Object.fromEntries(["screen", "sleep", "duration", "presets", "custom", "minutes", "error", "status",
  "hour", "forever", "saved-custom", "edit-custom", "cancel-duration", "back-duration"]
  .map(id => [id, document.getElementById(id)]));

let current = {screen: 0, sleep: 0, keep_screen: true, remaining_seconds: 0, last_duration_seconds: 3600};
let ready = false;
let busy = false;
let reading = false;
let revision = 0;

function describeDuration(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  return [hours && `${hours} h`, minutes && `${minutes} min`,
    rest && `${rest} s`].filter(Boolean).join(" ");
}

function render() {
  controls.sleep.checked = current.sleep > 0;
  controls.screen.checked = current.keep_screen;
  controls.sleep.disabled = !ready || busy || controls.duration.open;
  controls.screen.disabled = !ready || busy || current.sleep === 0;
  if (controls.duration.open) renderDuration();

  if (busy) controls.status.textContent = "Aggiornamento…";
  else if (!ready) controls.status.textContent = "Servizio non disponibile";
  else if (!current.sleep) controls.status.textContent = "PC attivo disattivato";
  else {
    const status = current.sleep === 2 ? "Sospensione: blocco non confermato" : "PC attivo";
    const timing = current.remaining_seconds
      ? `${describeDuration(current.remaining_seconds)} rimanenti` : "senza scadenza";
    let screen = "";
    if (current.keep_screen && current.screen !== 1) {
      screen = current.screen === 2 ? " · Schermo: blocco non confermato" : " · Schermo: blocco non attivo";
    }
    controls.status.textContent = `${status} · ${timing}${screen}`;
  }
}

function showError(message) {
  controls.error.textContent = message;
  controls.error.hidden = !message;
}
async function sync() {
  if (busy || reading || document.hidden) return;
  reading = true;
  const started = revision;
  try {
    const next = await invoke("state");
    if (!busy && started === revision) {
      if (!ready) showError("");
      ready = true;
      current = next;
      if (current.sleep !== 0 && controls.duration.open) controls.duration.close();
      render();
    }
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
function renderDuration() {
  const saved = current.last_duration_seconds;
  const custom = saved !== 0 && saved !== 3600;
  controls.hour.setAttribute("aria-pressed", String(saved === 3600));
  controls.forever.setAttribute("aria-pressed", String(saved === 0));
  controls["saved-custom"].hidden = !custom;
  controls["saved-custom"].textContent = custom ? `Personalizzata: ${describeDuration(saved)}` : "";
  for (const key of ["hour", "forever", "saved-custom", "edit-custom", "minutes"]) {
    controls[key].disabled = !ready || busy || current.sleep !== 0;
  }
}

function showDuration() {
  controls.custom.hidden = true;
  controls.presets.hidden = false;
  controls.duration.setAttribute("aria-labelledby", "duration-title");
  controls.duration.showModal();
  render();
  const saved = current.last_duration_seconds;
  controls[saved === 0 ? "forever" : saved === 3600 ? "hour" : "saved-custom"].focus();
}

function activate(seconds) {
  if (!controls.duration.open || busy || !ready || current.sleep !== 0) return;
  controls.duration.close();
  return run("power", {enabled: true, durationSeconds: seconds});
}

controls.hour.addEventListener("click", () => activate(3600));
controls.forever.addEventListener("click", () => activate(0));
controls["saved-custom"].addEventListener("click", () => activate(current.last_duration_seconds));
controls["cancel-duration"].addEventListener("click", () => controls.duration.close());
controls["edit-custom"].addEventListener("click", () => {
  const saved = current.last_duration_seconds;
  controls.minutes.value = saved > 0 ? Math.ceil(saved / 60) : 60;
  controls.presets.hidden = true;
  controls.custom.hidden = false;
  controls.duration.setAttribute("aria-labelledby", "custom-title");
  controls.minutes.focus();
});
controls["back-duration"].addEventListener("click", () => {
  controls.custom.hidden = true;
  controls.presets.hidden = false;
  controls.duration.setAttribute("aria-labelledby", "duration-title");
  controls["edit-custom"].focus();
});
controls.duration.addEventListener("close", () => {
  render();
  controls.sleep.focus();
});
controls.custom.addEventListener("submit", (event) => {
  event.preventDefault();
  const minutes = Number(controls.minutes.value);
  if (Number.isInteger(minutes) && minutes >= 1 && minutes <= 10080) return activate(minutes * 60);
});
controls.sleep.addEventListener("change", ({target}) => {
  if (!ready || busy || controls.duration.open) { render(); return; }
  if (target.checked && current.sleep === 0) showDuration();
  else if (!target.checked && current.sleep > 0) return run("power", {enabled: false, durationSeconds: 0});
});
controls.screen.addEventListener("change", ({target}) => {
  if (current.sleep === 0) { render(); return; }
  return run("screen_preference", {keep: target.checked});
});
document.addEventListener("visibilitychange", sync);
setInterval(sync, 1500);
sync();
