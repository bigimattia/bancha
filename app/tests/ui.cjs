const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    listeners: {}, attrs: {},
    addEventListener(name, callback) { this.listeners[name] = callback; },
    setAttribute(name, value) { this.attrs[name] = value; },
    showModal() { this.open = true; },
    close() { this.open = false; this.listeners.close?.(); },
    focus() { this.focused = true; },
  };
}

async function test() {
  const elements = Object.fromEntries(
    ["screen", "sleep", "duration", "presets", "custom", "minutes", "error", "status",
      "hour", "forever", "saved-custom", "edit-custom", "cancel-duration", "back-duration"]
      .map(id => [id, element()]));
  const doc = { ...element(), getElementById: name => elements[name], hidden: false };
  let saved = { screen: 0, sleep: 0, keep_screen: true, remaining_seconds: 0, last_duration_seconds: 0 };
  let rejectSleep = true, read;
  const calls = [];
  const invoke = async (command, args) => {
    if (command === "state") return read ? read : { ...saved };
    calls.push([command, {...args}]);
    if (command === "power") {
      if (rejectSleep) throw new Error("Portale non disponibile");
      saved.sleep = Number(args.enabled);
      saved.screen = Number(saved.keep_screen && args.enabled);
      saved.remaining_seconds = args.durationSeconds;
      if (args.enabled) saved.last_duration_seconds = args.durationSeconds;
    } else if (command === "screen_preference") {
      saved.keep_screen = args.keep;
      saved.screen = Number(saved.keep_screen && saved.sleep > 0);
    } else throw new Error(command);
    return { ...saved };
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/app.js"), "utf8"), {
    window: { __TAURI__: { core: { invoke } } }, document: doc, setInterval() {},
  });
  await new Promise(setImmediate);
  const change = (id, checked) => elements[id].listeners.change({target: {checked}});
  const click = id => elements[id].listeners.click();
  const submit = value => {
    elements.minutes.value = value;
    return elements.custom.listeners.submit({preventDefault() {}});
  };

  assert.equal(elements.sleep.checked, false);
  assert.equal(elements.screen.disabled, true);
  assert.equal(elements.screen.checked, true);
  await change("screen", false);
  assert.equal(calls.length, 0);
  await change("sleep", true);
  assert.equal(elements.duration.open, true);
  assert.equal(elements.sleep.checked, false);
  assert.equal(elements.forever.attrs["aria-pressed"], "true");
  assert.equal(elements.forever.focused, true);
  await click("cancel-duration");
  assert.equal(calls.length, 0);
  assert.equal(elements.duration.open, false);

  await change("sleep", true);
  await click("hour");
  assert.match(elements.error.textContent, /Portale non disponibile/);
  assert.equal(saved.last_duration_seconds, 0);
  rejectSleep = false;
  await change("sleep", true);
  await click("hour");
  assert.deepEqual(calls.at(-1), ["power", {enabled: true, durationSeconds: 3600}]);
  assert.match(elements.status.textContent, /1 h rimanenti/);
  assert.equal(saved.screen, 1);
  assert.equal(elements.screen.disabled, false);

  saved.sleep = 2;
  await doc.listeners.visibilitychange();
  assert.match(elements.status.textContent, /blocco non confermato/);
  let finish;
  read = new Promise(resolve => { finish = resolve; });
  const poll = doc.listeners.visibilitychange();
  await change("sleep", false);
  finish({ screen: 1, sleep: 1 });
  await poll;
  read = undefined;
  assert.equal(elements.sleep.checked, false);
  assert.equal(elements.screen.checked, true);
  assert.equal(elements.screen.disabled, true);

  await change("sleep", true);
  assert.equal(elements.hour.attrs["aria-pressed"], "true");
  await click("edit-custom");
  assert.equal(elements.custom.hidden, false);
  assert.equal(Number(elements.minutes.value), 60);
  await submit("10081");
  assert.equal(saved.sleep, 0);
  await click("back-duration");
  assert.equal(elements.hour.attrs["aria-pressed"], "true");
  await click("edit-custom");
  await submit("25");
  assert.deepEqual(calls.at(-1), ["power", {enabled: true, durationSeconds: 1500}]);
  await change("screen", false);
  assert.equal(saved.screen, 0);
  assert.equal(saved.sleep, 1);
  await change("sleep", false);

  await change("sleep", true);
  assert.equal(elements["saved-custom"].hidden, false);
  assert.equal(elements["saved-custom"].textContent, "Personalizzata: 25 min");
  assert.equal(elements["saved-custom"].focused, true);
  await click("saved-custom");
  assert.deepEqual(calls.at(-1), ["power", {enabled: true, durationSeconds: 1500}]);
  assert.equal(saved.screen, 0);
  await change("sleep", false);
  await change("sleep", true);
  await click("forever");
  assert.equal(saved.last_duration_seconds, 0);
  assert.match(elements.status.textContent, /senza scadenza/);
  console.log("UI: scelta all’attivazione, default, annullamento, timer, schermo e polling verificati");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
