const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    handlers: {}, value: "",
    addEventListener(name, callback) { this.handlers[name] = callback; },
    focus() { this.focused = true; },
    select() {},
  };
}
async function test() {
  const elements = Object.fromEntries(
    ["form", "minutes", "save", "cancel", "error"].map(id => ["duration-" + id, element()]));
  const input = elements["duration-minutes"];
  const calls = [];
  let failed = false;
  const invoke = async (command, args) => {
    calls.push([command, args?.durationSeconds]);
    if (command === "state") return {last_duration_seconds: 45 * 60};
    if (command === "duration_preference" && failed) throw new Error("Impossibile salvare");
  };
  const doc = {...element(), hasFocus: () => false, getElementById: name => elements[name]};
  const window = {...element(), __TAURI__: {core: {invoke}}};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/duration-popup.js"), "utf8"),
    {window, document: doc});
  const submit = () => elements["duration-form"].handlers.submit({preventDefault() {}});
  await window.handlers.focus();
  assert.equal(input.value, 45);
  assert.equal(input.focused, true);
  input.value = 10081;
  await submit();
  assert.deepEqual(calls, [["state", undefined]]);
  input.value = 25;
  failed = true;
  await submit();
  assert.match(elements["duration-error"].textContent, /Impossibile salvare/);
  assert.equal(calls.at(-1)[0], "duration_preference");
  failed = false;
  await submit();
  assert.deepEqual(calls.slice(-2), [["duration_preference", 1500], ["close_duration_popup", undefined]]);
  await window.handlers.focus();
  await elements["duration-cancel"].handlers.click();
  assert.deepEqual(calls.slice(-2), [["state", undefined], ["close_duration_popup", undefined]]);
  assert.ok(calls.every(([name]) => ["state", "duration_preference", "close_duration_popup"].includes(name)));
  console.log("macOS panel: prefill, validation, save, error and cancellation checked");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
