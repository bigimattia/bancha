const invoke = window.__TAURI__.core.invoke;
const form = document.getElementById("duration-form");
const minutes = document.getElementById("duration-minutes");
const save = document.getElementById("duration-save");
const cancel = document.getElementById("duration-cancel");
const error = document.getElementById("duration-error");

let saving = false;
let generation = 0;
function ready(enabled) {
  save.disabled = minutes.disabled = !enabled;
}
function showError(message) {
  error.textContent = message;
  error.hidden = !message;
}
async function loadDuration() {
  if (saving) return;
  const request = ++generation;
  showError("");
  ready(false);
  try {
    const state = await invoke("state");
    if (request !== generation || saving) return;
    minutes.value = Math.ceil(state.last_duration_seconds / 60) || 60;
    ready(true);
    minutes.focus();
    minutes.select();
  } catch (reason) {
    if (request === generation) showError(String(reason));
  }
}
async function dismiss() {
  if (saving) return;
  ++generation;
  try { await invoke("close_duration_popup"); }
  catch (reason) { showError(String(reason)); }
}
window.addEventListener("focus", loadDuration);
if (document.hasFocus()) loadDuration();
cancel.addEventListener("click", dismiss);
document.addEventListener("keydown", event => {
  if (event.key === "Escape") { event.preventDefault(); dismiss(); }
});
form.addEventListener("submit", async event => {
  event.preventDefault();
  const value = Number(minutes.value);
  if (saving || save.disabled || !Number.isInteger(value) || value < 1 || value > 10080) return;
  saving = cancel.disabled = true;
  showError("");
  ready(false);
  try {
    await invoke("duration_preference", {durationSeconds: value * 60});
    await invoke("close_duration_popup");
  } catch (reason) {
    showError(String(reason));
  } finally {
    saving = cancel.disabled = false;
    ready(true);
  }
});
