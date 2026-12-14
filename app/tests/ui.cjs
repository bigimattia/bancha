const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    listeners: {},
    addEventListener(name, callback) { this.listeners[name] = callback; },
    showModal() { this.open = true; },
    options: [{}, {}, {}],
    append(option) { this.options.push(option); },
  };
}

async function test() {
  const elements = Object.fromEntries(["screen", "sleep", "duration", "custom", "minutes", "error", "status"].map(id => [id, element()]));
  const doc = { ...element(), getElementById: name => elements[name], createElement: element, hidden: false };
  let saved = { screen: 0, sleep: 0, keep_screen: false, remaining_seconds: 0 };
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
    } else if (command === "screen_preference") {
      saved.keep_screen = args.keep;
      saved.screen = Number(saved.keep_screen && saved.sleep > 0);
    } else throw new Error(command);
    return { ...saved };
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/app.js"), "utf8"), {
    window: { __TAURI__: { core: { invoke } } },
    document: doc,
    setInterval() {},
  });
  await new Promise(setImmediate);
  assert.equal(elements.sleep.checked, false);
  assert.equal(elements.screen.disabled, false);
  const change = (id, fields) => elements[id].listeners.change({target: fields});
  await change("screen", {checked:true});
  assert.equal(elements.screen.checked, true);
  assert.equal(saved.screen, 0);
  await change("sleep", {checked:true});
  assert.match(elements.error.textContent, /Portale non disponibile/);
  rejectSleep = false;
  await change("sleep", {checked:true});
  assert.deepEqual(calls.at(-1), ["power", {enabled: true, durationSeconds: 3600}]);
  assert.match(elements.status.textContent, /1 h rimanenti/);
  assert.equal(saved.screen, 1);
  saved.sleep = 2;
  await doc.listeners.visibilitychange();
  assert.match(elements.status.textContent, /blocco non confermato/);
  let finish;
  read = new Promise(resolve => { finish = resolve; });
  const poll = doc.listeners.visibilitychange();
  await change("sleep", {checked:false});
  finish({ screen: 1, sleep: 1 });
  await poll;
  read = undefined;
  assert.equal(elements.sleep.checked, false);
  assert.equal(elements.screen.checked, true);
  await change("duration", {value:"0"});
  await change("sleep", {checked:true});
  assert.match(elements.status.textContent, /senza scadenza/);
  await change("sleep", {checked:false});
  await change("duration", {value:"custom"});
  assert.equal(elements.custom.open, true);
  elements.custom.returnValue = "save";
  elements.minutes.value = "25";
  elements.custom.listeners.close();
  assert.equal(elements.duration.options[2].textContent, "Personalizzata: 25 min");
  assert.equal(elements.duration.options[3].value, "edit");
  await change("sleep", {checked:true});
  assert.deepEqual(calls.at(-1), ["power", {enabled: true, durationSeconds: 1500}]);
  console.log("UI: preferenza schermo, timer, errori e polling verificati");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
