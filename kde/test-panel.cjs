const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const qml = fs.readFileSync(path.join(__dirname, "widget/contents/ui/main.qml"), "utf8");
// Run the JS bodies from the actual widget, without requiring a Plasma session.
const functions = qml.slice(qml.indexOf("    function loadPlasmaControl()"), qml.indexOf("    Connections {"));
function panel(installed) {
    const calls = [];
    const state = { active: false };
    const control = {
        inhibit(reason) { calls.push(["inhibit", reason]); },
        uninhibit() { calls.push(["uninhibit"]); }
    };
    const context = vm.createContext({
        calls, root: {}, plasmaPending: false, plasmaError: "", plasmaControl: null,
        get plasmaActive() { return state.active; },
        run: (action) => calls.push([action]),
        plasmaTimeout: { restart() { calls.push(["watchdog"]); } },
        Qt: { createQmlObject(source) {
            const module = source.match(/^import ([^;]+);/)[1];
            if (module !== installed) throw new Error("Missing module");
            assert.match(source, /InhibitionControl \{ isSilent: true \}/);
            return control;
        } }
    });
    vm.runInContext(functions + "\nplasmaControl = loadPlasmaControl();", context);
    return { context, state, calls, click: () => vm.runInContext("togglePanel()", context) };
}

for (const module of ["org.kde.plasma.private.inhibition", "org.kde.plasma.private.batterymonitor"]) {
    test("uses shared native state via " + module, () => {
        const { context, state, calls, click } = panel(module);
        click();
        click(); // no duplicate request while Plasma is responding
        assert.deepEqual(calls, [["watchdog"], ["inhibit", "Bancha"]]);
        // Plasma reports its state via isManuallyInhibitedChanged.
        state.active = true;
        context.plasmaPending = false;
        click();
        assert.deepEqual(calls.slice(2), [["watchdog"], ["uninhibit"]]);
    });
}

test("falls back to Bancha timer if Plasma's private modules are missing", () => {
    const { calls, click } = panel(null);
    click();
    assert.deepEqual(calls, [["toggle"]]);
});
