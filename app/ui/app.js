const invoke = window.__TAURI__.core.invoke;
const controls = Object.fromEntries(["screen", "sleep", "duration", "duration-choice", "custom", "minutes",
  "error", "status", "saved-custom", "cancel-duration", "restore-setting", "restore-power"].map(id => [id, document.getElementById(id)]));

let current = {screen: 0, sleep: 0, keep_screen: true, remaining_seconds: 0, last_duration_seconds: 0};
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
  controls["restore-power"].checked = current.restore_power_on_launch === true;
  controls["restore-power"].disabled = !ready || busy;
  const picker = controls["duration-choice"];
  const saved = current.last_duration_seconds;
  const custom = saved !== 0 && saved !== 3600;
  controls["saved-custom"].hidden = !custom;
  controls["saved-custom"].disabled = !custom;
  controls["saved-custom"].textContent = custom ? `Personalizzata: ${describeDuration(saved)}` : "";
  picker.disabled = !ready || busy;
  picker.value = custom ? "saved" : String(saved);
  controls.minutes.disabled = !ready || busy;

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
controls["duration-choice"].addEventListener("change", ({target}) => {
  if (!ready || busy) { render(); return; }
  if (target.value === "custom") {
    const saved = current.last_duration_seconds;
    controls.minutes.value = saved > 0 ? Math.ceil(saved / 60) : 60;
    controls.duration.showModal();
    render();
    controls.minutes.focus();
  } else if (target.value === "0" || target.value === "3600") {
    return run("duration_preference", {durationSeconds: Number(target.value)});
  }
});
controls["cancel-duration"].addEventListener("click", () => controls.duration.close());
controls.duration.addEventListener("close", () => {
  render();
  controls["duration-choice"].focus();
});
controls.custom.addEventListener("submit", (event) => {
  event.preventDefault();
  const minutes = Number(controls.minutes.value);
  if (!controls.duration.open || busy || !ready || !Number.isInteger(minutes) || minutes < 1 || minutes > 10080) return;
  controls.duration.close();
  return run("duration_preference", {durationSeconds: minutes * 60});
});
controls.sleep.addEventListener("change", ({target}) => {
  if (!ready || busy || controls.duration.open) { render(); return; }
  if (target.checked !== (current.sleep > 0)) return run("power", {enabled: target.checked});
});
controls.screen.addEventListener("change", ({target}) => {
  if (current.sleep === 0) { render(); return; }
  return run("screen_preference", {keep: target.checked});
});
controls["restore-power"].addEventListener("change", ({target}) => {
  if (controls["restore-setting"].hidden) { render(); return; }
  return run("restore_preference", {keep: target.checked});
});
document.addEventListener("visibilitychange", sync);
setInterval(sync, 1500);
sync();

// The same frontend ships in the Flatpak and the macOS app.
invoke("platform").then(platform => {
  if (platform !== "macos") return;
  controls["restore-setting"].hidden = false;
  document.querySelectorAll(".command input[readonly]").forEach(input => {
    input.value = input.value.replace(
      "flatpak run --command=bancha-cli io.github.bigimattia.Bancha",
      '"/Applications/Bancha.app/Contents/MacOS/bancha-cli"'
    );
  });
}).catch(() => {});
