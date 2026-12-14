import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as Plasma5Support

PlasmoidItem {
    id: root

    property bool busy: false
    property bool known: false
    property int powerState: 0
    property real remaining: 0
    property int duration: 3600
    property string errorText: ""
    property bool actionError: false
    property string pending: ""

    readonly property string dbus: "gdbus call --session --timeout 20"
        + " --dest io.github.bigimattia.Bancha.Control"
        + " --object-path /io/github/bigimattia/Bancha/Control"
        + " --method io.github.bigimattia.Bancha.Control1."

    function run(action, enabled, seconds) {
        if (busy)
            return
        let method
        switch (action) {
        case "state":
            method = "PowerState"
            break
        case "open":
            method = "OpenApp"
            break
        case "change":
            if (typeof enabled !== "boolean" || !Number.isSafeInteger(seconds) || seconds < 0)
                return
            method = "SetPower " + (enabled ? "true" : "false") + " " + seconds
            break
        default:
            return
        }
        busy = true
        pending = action
        executor.connectSource(dbus + method)
    }

    Plasma5Support.DataSource {
        id: executor
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            if (data["exit code"] === undefined)
                return
            disconnectSource(source)
            const action = root.pending
            root.busy = false
            root.pending = ""
            if (Number(data["exit code"]) !== 0 || Number(data["exit status"]) !== 0) {
                if (action !== "open")
                    root.known = false
                if (action !== "state" || !root.actionError) {
                    root.errorText = String(data["stderr"] || "Servizio Bancha non disponibile").trim()
                    root.actionError = action !== "state"
                }
                return
            }
            if (action !== "open") {
                // GVariant puts the same fields in order for a struct or a flat reply.
                const state = String(data["stdout"] || "").match(/(?:byte\s+)?(0x0[012]),\s*(?:byte\s+)?0x0[012],\s*(?:true|false),\s*(?:uint64\s+)?(\d+)/)
                if (!state) {
                    root.known = false
                    root.errorText = "Risposta di Bancha non riconosciuta"
                    return
                }
                root.powerState = Number(state[1])
                root.remaining = Number(state[2])
                root.known = true
            }
            if (action !== "state" || !root.actionError) {
                root.errorText = ""
                root.actionError = false
            }
        }
    }

    onExpandedChanged: if (expanded) run("state")
    Timer {
        interval: 2000
        repeat: true
        running: root.expanded
        onTriggered: root.run("state")
    }

    compactRepresentation: QQC.ToolButton {
        Accessible.name: "Bancha"
        icon.source: Qt.resolvedUrl("../images/bancha.png")
        icon.color: "transparent"
        onClicked: root.expanded = !root.expanded
    }
    fullRepresentation: ColumnLayout {
        Layout.minimumWidth: Kirigami.Units.gridUnit * 16
        Layout.preferredWidth: Kirigami.Units.gridUnit * 18
        Layout.preferredHeight: implicitHeight
        QQC.Label {
            text: "Bancha"
            font.bold: true
        }
        QQC.Switch {
            Layout.fillWidth: true
            text: "PC attivo"
            enabled: root.known && !root.busy
            checked: root.known && root.powerState !== 0
            onToggled: root.run("change", checked, checked ? root.duration : 0)
        }
        QQC.ComboBox {
            id: durationSelector
            Layout.fillWidth: true
            Accessible.name: "Durata della prossima attivazione"
            model: ["1 ora", "Senza limite", "Personalizzata…"]
            enabled: root.known && root.powerState === 0 && !root.busy
            onActivated: function(index) {
                if (index === 0)
                    root.duration = 3600
                else if (index === 1)
                    root.duration = 0
                else
                    customDuration.open()
            }
        }
        QQC.Dialog {
            id: customDuration
            title: "Durata personalizzata (minuti)"
            modal: true
            standardButtons: QQC.Dialog.Ok | QQC.Dialog.Cancel
            contentItem: QQC.SpinBox {
                id: minutes
                from: 1
                to: 10080
                value: root.duration > 0 ? Math.min(10080, root.duration / 60) : 60
                editable: true
            }
            onAccepted: root.duration = minutes.value * 60
            onRejected: durationSelector.currentIndex = root.duration === 0 ? 1 : (root.duration === 3600 ? 0 : 2)
        }
        QQC.Label {
            Layout.fillWidth: true
            visible: root.known && root.powerState !== 0
            text: (root.powerState === 2 ? "Non confermato" : "Attivo")
                  + (root.remaining > 0 ? " · " + Math.ceil(root.remaining / 60) + " min" : " · Senza limite")
        }
        QQC.Label {
            Layout.fillWidth: true
            visible: root.errorText.length > 0
            text: root.errorText
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        QQC.Button {
            text: "Apri app"
            enabled: !root.busy
            onClicked: root.run("open")
        }
    }
}
