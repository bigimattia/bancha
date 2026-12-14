const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    listeners: {},
    addEventListener(name, callback) { this.listeners[name] = callback; },
  };
}

async function test() {
  const elements = Object.fromEntries(["screen", "sleep", "stop", "error", "status"].map(id => [id, element()]));
  const doc = { ...element(), getElementById: name => elements[name], hidden: false };
  let saved = { screen: 0, sleep: 0 }, rejectSleep = true, read;
  const invoke = async (command, args) => {
    if (command === "state") return read ? read : { ...saved };
    if (command === "toggle") {
      if (args.mode === "sleep" && rejectSleep) throw new Error("Portale non disponibile");
      saved[args.mode] = Number(args.enabled);
    } else if (command === "disable_all") {
      saved = { screen: 0, sleep: 0 };
    } else throw new Error(command);
    return { ...saved };
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/app.js"), "utf8"), {
    window: { __TAURI__: { core: { invoke } } },
    document: doc,
    setInterval() {},
  });
  await new Promise(setImmediate);
  assert.equal(elements.screen.disabled, false);
  assert.equal(elements.screen.checked, false);
  assert.equal(elements.sleep.checked, false);
  const flip = (id, checked) => elements[id].listeners.change({ target: { checked } });
  await flip("screen", true);
  await flip("sleep", true);
  assert.equal(elements.screen.checked, true);
  assert.equal(elements.sleep.checked, false);
  assert.match(elements.error.textContent, /Portale non disponibile/);
  rejectSleep = false;
  await flip("sleep", true);
  assert.equal(elements.sleep.checked, true);
  assert.equal(elements.error.hidden, true);
  saved.screen = 2;
  await doc.listeners.visibilitychange();
  assert.match(elements.status.textContent, /Schermo: richiesta inviata, effetto non confermato/);
  assert.equal(elements.screen.checked, true);
  // A poll captured an old state, but finishes after the action.
  let finish;
  read = new Promise(resolve => { finish = resolve; });
  const poll = doc.listeners.visibilitychange();
  await elements.stop.listeners.click();
  finish({ screen: 2, sleep: 1 });
  await poll;
  assert.equal(elements.stop.disabled, true);
  assert.equal(elements.screen.checked, false);
  assert.equal(elements.sleep.checked, false);
  console.log("UI: stato iniziale, rifiuto, doppi switch e polling verificati");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
