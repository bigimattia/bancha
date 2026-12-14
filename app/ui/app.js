const invoke = window.__TAURI__.core.invoke;
const controls = Object.fromEntries(["screen", "sleep", "duration", "custom", "minutes", "error", "status"]
  .map(id => [id, document.getElementById(id)]));

let current = {screen: 0, sleep: 0, keep_screen: false, remaining_seconds: 0};
let ready = false;
let busy = false;
let reading = false;
let revision = 0;
let duration = "3600";
let customMinutes = 60;

function describeDuration(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return [hours && `${hours} h`, minutes && `${minutes} min`,
    !hours && !minutes && `${seconds} s`].filter(Boolean).join(" ");
}

function render() {
  controls.sleep.checked = current.sleep > 0;
  controls.screen.checked = current.keep_screen;
  controls.duration.value = duration;
  for (const key of ["sleep", "screen", "duration"]) controls[key].disabled = !ready || busy;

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
controls.duration.addEventListener("change", (event) => {
  const value = event.target.value;
  if (value !== "custom" && value !== "edit") {
    duration = value;
    return;
  }
  controls.minutes.value = customMinutes;
  controls.custom.returnValue = "";
  controls.custom.showModal();
});
controls.custom.addEventListener("close", () => {
  if (controls.custom.returnValue === "save") {
    const entered = Number(controls.minutes.value);
    if (Number.isInteger(entered) && entered >= 1 && entered <= 10080) {
      duration = "custom";
      customMinutes = entered;
      controls.duration.options[2].textContent = `Personalizzata: ${entered} min`;
      // Use a distinct menu item so an already selected custom value can be edited.
      if (controls.duration.options.length === 3) {
        const edit = document.createElement("option");
        edit.value = "edit";
        edit.textContent = "Modifica durata…";
        controls.duration.append(edit);
      }
    }
  }
  render();
});
controls.sleep.addEventListener("change", ({target}) => run("power", {
  enabled: target.checked,
  durationSeconds: target.checked ? duration === "custom" ? customMinutes * 60 : Number(duration) : 0,
}));
controls.screen.addEventListener("change", ({target}) => run("screen_preference", {keep: target.checked}));
document.addEventListener("visibilitychange", sync);
setInterval(sync, 1500);
sync();
