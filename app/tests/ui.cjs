const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    listeners: {},
    addEventListener(name, callback) { this.listeners[name] = callback; },
    showModal() { this.open = true; },
    close() { this.open = false; this.listeners.close?.(); },
    focus() { this.focused = true; },
  };
}

async function test(platform) {
  const elements = Object.fromEntries(
    ["screen", "sleep", "duration", "duration-choice", "custom", "minutes",
      "error", "status", "saved-custom", "cancel-duration", "restore-setting", "restore-power"].map(id => [id, element()]));
  elements["restore-setting"].hidden = true;
  const commands = ["toggle", "off"].map(action => ({
    value: `flatpak run --command=bancha-cli io.github.bigimattia.Bancha power ${action}`,
  }));
  const doc = { ...element(), getElementById: name => elements[name], hidden: false,
    querySelectorAll: () => commands };
  let saved = { screen: 0, sleep: 0, keep_screen: true, remaining_seconds: 0, last_duration_seconds: 0 };
  let rejectSleep = true, read;
  const calls = [];
  const invoke = async (command, args) => {
    if (command === "platform") return platform;
    if (command === "state") return read ? read : { ...saved };
    calls.push([command, {...args}]);
    if (command === "power") {
      if (rejectSleep) throw new Error("Portale non disponibile");
      saved.sleep = Number(args.enabled);
      saved.screen = Number(saved.keep_screen && args.enabled);
      saved.remaining_seconds = args.enabled ? saved.last_duration_seconds : 0;
    } else if (command === "duration_preference") {
      saved.last_duration_seconds = args.durationSeconds;
    } else if (command === "screen_preference") {
      saved.keep_screen = args.keep;
      saved.screen = Number(saved.keep_screen && saved.sleep > 0);
    } else if (command === "restore_preference") {
      saved.restore_power_on_launch = args.keep;
    } else throw new Error(command);
    return { ...saved };
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../ui/app.js"), "utf8"), {
    window: { __TAURI__: { core: { invoke } } }, document: doc, setInterval() {},
  });
  await new Promise(setImmediate);
  const change = (id, checked) => elements[id].listeners.change({target: {checked}});
  const picker = elements["duration-choice"];
  const choose = value => { picker.value = value; return picker.listeners.change({target: picker}); };
  const submit = value => {
    elements.minutes.value = value;
    return elements.custom.listeners.submit({preventDefault() {}});
  };

  const prefix = platform === "macos"
    ? '"/Applications/Bancha.app/Contents/MacOS/bancha-cli"'
    : "flatpak run --command=bancha-cli io.github.bigimattia.Bancha";
  assert.deepEqual(commands.map(input => input.value), [`${prefix} power toggle`, `${prefix} power off`]);
  assert.equal(picker.value, "0");
  assert.equal(elements.screen.disabled, true);
  assert.equal(elements.screen.checked, true);
  await change("screen", false);
  assert.equal(calls.length, 0);
  assert.equal(elements["restore-setting"].hidden, platform !== "macos");
  assert.equal(elements["restore-power"].checked, false);
  await change("restore-power", true);
  if (platform === "macos") {
    assert.deepEqual(calls.at(-1), ["restore_preference", {keep: true}]);
    assert.equal(elements["restore-power"].checked, true);
    assert.equal(saved.sleep, 0);
    await change("restore-power", false);
    assert.equal(elements["restore-power"].checked, false);
  } else {
    assert.equal(calls.length, 0);
  }
  await change("sleep", true);
  assert.match(elements.error.textContent, /Portale non disponibile/);
  assert.equal(saved.last_duration_seconds, 0);
  assert.ok(!elements.duration.open);
  rejectSleep = false;
  await change("sleep", true);
  assert.deepEqual(calls.at(-1), ["power", {enabled: true}]);
  assert.match(elements.status.textContent, /senza scadenza/);
  assert.ok(!elements.duration.open);
  assert.equal(saved.screen, 1);
  assert.equal(elements.screen.disabled, false);

  // A duration edit does not restart a live inhibitor or set a deadline.
  await choose("3600");
  assert.deepEqual(calls.at(-1), ["duration_preference", {durationSeconds: 3600}]);
  assert.equal(saved.remaining_seconds, 0);
  await change("sleep", false);
  await change("sleep", true);
  assert.match(elements.status.textContent, /1 h rimanenti/);
  assert.ok(!elements.duration.open);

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

  const before = calls.length;
  await choose("custom");
  assert.equal(elements.duration.open, true);
  assert.equal(Number(elements.minutes.value), 60);
  await submit("10081");
  assert.equal(calls.length, before);
  elements["cancel-duration"].listeners.click();
  assert.equal(picker.value, "3600");
  assert.equal(calls.length, before);
  await choose("custom");
  await submit("25");
  assert.deepEqual(calls.at(-1), ["duration_preference", {durationSeconds: 1500}]);
  assert.equal(saved.sleep, 0);
  assert.equal(picker.value, "saved");
  assert.equal(elements["saved-custom"].textContent, "Personalizzata: 25 min");
  await change("sleep", true);
  assert.equal(saved.remaining_seconds, 1500);
  assert.ok(!elements.duration.open);
  await change("screen", false);
  assert.equal(saved.screen, 0);
  assert.equal(saved.sleep, 1);
  await change("sleep", false);
  assert.equal(elements.screen.disabled, true);
  assert.equal(elements.screen.checked, false);
  await choose("0");
  await change("sleep", true);
  assert.equal(saved.last_duration_seconds, 0);
  assert.match(elements.status.textContent, /senza scadenza/);
  console.log(platform + " UI: un clic, durata persistita, timer invariato, annullamento, schermo e polling verificati");
}
test("linux").then(() => test("macos")).catch(error => { console.error(error); process.exitCode = 1; });
