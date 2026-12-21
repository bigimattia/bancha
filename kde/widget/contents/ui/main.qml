import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as Plasma5Support

PlasmoidItem {
    id: root

    activationTogglesExpanded: false
    // Plasma may handle a panel right-click itself (for example in edit mode).
    // Keep the Bancha actions available in that native context menu as well.
    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: "Durata predefinita…"
            onTriggered: root.expanded = true
        },
        PlasmaCore.Action {
            text: "Preferenze…"
            onTriggered: root.run("open")
        }
    ]

    // The host battery applet owns this manual inhibition. Do not mirror it
    // with an independent Bancha portal request: KDE could not switch that off.
    property var plasmaControl: null
    property bool plasmaPending: false
    property string plasmaError: ""
    readonly property bool plasmaActive: plasmaControl?.isManuallyInhibited ?? false

    function loadPlasmaControl() {
        // Plasma moved the shared controller into a separate module. Keep the
        // widget usable if a distribution does not ship either private API.
        for (const module of ["org.kde.plasma.private.inhibition", "org.kde.plasma.private.batterymonitor"]) {
            try {
                return Qt.createQmlObject("import " + module
                    + "; InhibitionControl { isSilent: true }", root, "bancha-plasma-inhibition")
            } catch (error) {
                // Older releases use the next module; absence is a valid fallback.
            }
        }
        return null
    }

    function togglePanel() {
        if (!plasmaControl) {
            run("toggle")
            return
        }
        if (plasmaPending)
            return
        plasmaError = ""
        plasmaPending = true
        plasmaTimeout.restart()
        if (plasmaActive)
            plasmaControl.uninhibit()
        else
            plasmaControl.inhibit("Bancha")
    }

    Connections {
        target: root.plasmaControl
        function onIsManuallyInhibitedChanged() {
            root.plasmaPending = false
            root.plasmaError = ""
            plasmaTimeout.stop()
        }
        function onIsManuallyInhibitedErrorChanged() {
            if (!root.plasmaPending)
                return
            root.plasmaPending = false
            plasmaTimeout.stop()
            root.plasmaError = "Plasma non ha confermato il blocco."
        }
    }

    Timer {
        id: plasmaTimeout
        interval: 5000
        onTriggered: {
            root.plasmaPending = false
            root.plasmaError = "Plasma non ha confermato il blocco."
        }
    }

    property bool busy: false
    property bool known: false
    property int powerState: 0
    property real remaining: 0
    property int duration: 0
    property bool togglePending: false
    property string errorText: ""
    property bool actionError: false
    property string pending: ""
    readonly property int durationIndex: duration === 0 ? 0 : (duration === 3600 ? 1 : 2)

    readonly property string dbus: "gdbus call --session --timeout 20"
        + " --dest io.github.bigimattia.Bancha.Control"
        + " --object-path /io/github/bigimattia/Bancha/Control"
        + " --method io.github.bigimattia.Bancha.Control1."

    function run(action, enabled, seconds) {
        if (busy) {
            if (action === "toggle")
                togglePending = !togglePending
            return
        }
        let method
        switch (action) {
        case "state":
            method = "PowerStateDetails"
            break
        case "open":
            method = "OpenApp"
            break
        case "toggle":
            method = "TogglePowerRemembered"
            break
        case "duration":
            if (!Number.isSafeInteger(seconds) || seconds < 0 || seconds > 604800)
                return
            method = "SetDurationPreference " + seconds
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
            if (root.togglePending) {
                root.togglePending = false
                Qt.callLater(() => root.run("toggle"))
            }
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
                const state = String(data["stdout"] || "").match(/(?:byte\s+)?(0x0[012]),\s*(?:byte\s+)?0x0[012],\s*(?:true|false),\s*(?:uint64\s+)?(\d+)(?:,\s*(?:uint64\s+)?(\d+))?/)
                if (!state) {
                    root.known = false
                    root.errorText = "Risposta di Bancha non riconosciuta"
                    return
                }
                root.powerState = Number(state[1])
                root.remaining = Number(state[2])
                if (state[3] !== undefined)
                    root.duration = Number(state[3])
                root.known = true
            }
            if (action !== "state" || !root.actionError) {
                root.errorText = ""
                root.actionError = false
            }
        }
    }

    Component.onCompleted: {
        plasmaControl = loadPlasmaControl()
        run("state")
    }
    onExpandedChanged: if (expanded) run("state")
    Timer {
        interval: root.expanded ? 2000 : 5000
        repeat: true
        running: true
        onTriggered: root.run("state")
    }

    compactRepresentation: QQC.ToolButton {
        Accessible.name: "Bancha"
        icon.source: Qt.resolvedUrl("../images/bancha.png")
        icon.color: "transparent"
        opacity: root.plasmaControl ? (root.plasmaActive ? 1 : 0.55)
            : (!root.known || root.powerState === 0 ? 0.55 : root.powerState === 2 ? 0.76 : 1)
        onClicked: root.togglePanel()
        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.RightButton
            onClicked: root.expanded = !root.expanded
        }
    }
    fullRepresentation: ColumnLayout {
        Layout.minimumWidth: Kirigami.Units.gridUnit * 16
        Layout.preferredWidth: Kirigami.Units.gridUnit * 18
        Layout.preferredHeight: implicitHeight
        QQC.Label {
            text: "Bancha"
            font.bold: true
        }
        QQC.Label {
            Layout.fillWidth: true
            visible: root.plasmaControl !== null
            text: root.plasmaActive ? "Blocco Batteria di KDE · attivo" : "Blocco Batteria di KDE · disattivo"
        }
        QQC.Label {
            Layout.fillWidth: true
            visible: root.plasmaError.length > 0
            text: root.plasmaError
            wrapMode: Text.Wrap
        }
        QQC.Label {
            visible: root.plasmaControl !== null
            text: "Timer Bancha (separato)"
            font.bold: true
        }
        QQC.ComboBox {
            id: durationSelector
            Layout.fillWidth: true
            Accessible.name: "Durata della prossima attivazione"
            model: ["Senza scadenza", "1 ora", "Personalizzata…"]
            currentIndex: root.durationIndex
            enabled: root.known && !root.busy
            onActivated: function(index) {
                if (index === 0)
                    root.run("duration", false, 0)
                else if (index === 1)
                    root.run("duration", false, 3600)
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
            onAccepted: root.run("duration", false, minutes.value * 60)
            onClosed: durationSelector.currentIndex = Qt.binding(() => root.durationIndex)
        }
        QQC.Label {
            Layout.fillWidth: true
            text: !root.known ? "Stato non disponibile" : root.powerState === 0 ? "PC attivo · disattivo"
                : (root.powerState === 2 ? "Non confermato" : "PC attivo")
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
            visible: root.plasmaControl !== null
            enabled: root.known && !root.busy
            text: root.powerState === 0 ? "Avvia timer Bancha" : "Disattiva timer Bancha"
            onClicked: root.run("toggle")
        }
        QQC.Button {
            text: "Preferenze…"
            enabled: !root.busy
            onClicked: root.run("open")
        }
    }
}
