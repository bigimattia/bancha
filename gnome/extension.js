import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Clutter from 'gi://Clutter';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as ModalDialog from 'resource:///org/gnome/shell/ui/modalDialog.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const BUS = 'io.github.bigimattia.Bancha.Control';
const PATH = '/io/github/bigimattia/Bancha/Control';
const IFACE = 'io.github.bigimattia.Bancha.Control1';
const OFF = 0;
const REQUESTED = 2;

function call(method, args, cancellable) {
    return new Promise((resolve, reject) => {
        Gio.DBus.session.call(BUS, PATH, IFACE, method, args, null,
            Gio.DBusCallFlags.NONE, 15000, cancellable, (bus, result) => {
                try {
                    resolve(bus.call_finish(result).deepUnpack());
                } catch (error) {
                    reject(error);
                }
            });
    });
}

export default class BanchaExtension extends Extension {
    enable() {
        this._lifetime = new Gio.Cancellable();
        this._button = new PanelMenu.Button(0.5, 'Bancha');
        this._icon = new St.Icon({
            gicon: new Gio.FileIcon({file: this.dir.get_child('icon.png')}),
            style_class: 'system-status-icon',
            opacity: 140,
        });
        this._button.add_child(this._icon);
        this._summary = new PopupMenu.PopupMenuItem('PC attivo · …', {reactive: false});
        this._button.menu.addMenuItem(this._summary);
        this._status = new PopupMenu.PopupMenuItem('', {reactive: false});
        this._status.hide();
        const duration = new PopupMenu.PopupSubMenuMenuItem('Durata predefinita');
        this._button.menu.addMenuItem(duration);
        this._presets = [
            duration.menu.addAction('Senza scadenza', () => this._setDuration(0)),
            duration.menu.addAction('1 ora', () => this._setDuration(3600)),
            duration.menu.addAction('Personalizzata…', () => this._askDuration()),
        ];
        this._button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this._button.menu.addMenuItem(this._status);
        this._open = this._button.menu.addAction('Preferenze…', () => this._run('OpenApp', null, true));
        this._button.connect('captured-event', (_, event) => {
            if (![Clutter.EventType.BUTTON_PRESS, Clutter.EventType.BUTTON_RELEASE].includes(event.type()))
                return Clutter.EVENT_PROPAGATE;
            const button = event.get_button();
            if (button !== 1 && button !== 3)
                return Clutter.EVENT_PROPAGATE;
            if (event.type() === Clutter.EventType.BUTTON_RELEASE) {
                if (button === 3 || (event.get_state() & Clutter.ModifierType.CONTROL_MASK))
                    this._button.menu.toggle();
                else {
                    this._button.menu.close();
                    this._run('TogglePowerRemembered', null, true);
                }
            }
            return Clutter.EVENT_STOP;
        });
        this._button.menu.connect('open-state-changed', (_, open) => {
            if (open)
                this._run('PowerStateDetails', null, false);
        });
        Main.panel.addToStatusArea(this.uuid, this._button);
        this._run('PowerStateDetails', null, false);
        this._poll = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 5, () => {
            this._run('PowerStateDetails', null, false);
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopPoll() {
        if (this._poll) {
            GLib.Source.remove(this._poll);
            this._poll = 0;
        }
    }

    _setDuration(seconds) {
        this._run('SetDurationPreference', new GLib.Variant('(t)', [seconds]), true);
    }

    _askDuration() {
        this._button.menu.close();
        if (this._dialog)
            return;

        const dialog = new ModalDialog.ModalDialog();
        this._dialog = dialog;
        const entry = new St.Entry({hint_text: 'Minuti', can_focus: true,
            style_class: 'modal-dialog-password-entry'});
        entry.set_text(String(Math.max(1, Math.ceil((this._duration || 3600) / 60))));
        const error = new St.Label({text: ''});
        dialog.contentLayout.add_child(new St.Label({text: 'Durata della prossima attivazione (minuti)'}));
        dialog.contentLayout.add_child(entry);
        dialog.contentLayout.add_child(error);
        const confirm = () => {
            const text = entry.get_text().trim();
            const minutes = Number(text);
            if (!/^\d+$/.test(text) || !Number.isSafeInteger(minutes) ||
                minutes < 1 || minutes > 10080) {
                error.text = 'Inserisci un numero da 1 a 10080.';
                return;
            }
            dialog.close();
            this._setDuration(minutes * 60);
        };
        dialog.setButtons([
            {label: 'Annulla', action: () => dialog.close(), key: Clutter.KEY_Escape},
            {label: 'Salva', action: confirm, default: true},
        ]);
        dialog.setInitialKeyFocus(entry);
        entry.clutter_text.connect('activate', confirm);
        dialog.connect('closed', () => {
            if (this._dialog === dialog)
                this._dialog = null;
        });
        if (!dialog.open()) {
            this._dialog = null;
            dialog.destroy();
        }
    }

    _updatePower(state) {
        const [suspend, screen, screenPreference, remaining, duration] = state;
        const seconds = Number(remaining);
        if (![4, 5].includes(state.length) || ![0, 1, 2].includes(suspend) ||
            ![0, 1, 2].includes(screen) || typeof screenPreference !== 'boolean' ||
            !['number', 'bigint'].includes(typeof remaining) || !Number.isSafeInteger(seconds) || seconds < 0)
            throw new Error('Risposta di stato non valida');
        this._active = suspend !== OFF;
        let label = this._active ? 'PC attivo · attivo' : 'PC attivo · disattivo';
        if (suspend === REQUESTED)
            label = 'PC attivo · non confermato';
        if (this._active) {
            if (seconds > 0) {
                const minutes = Math.ceil(seconds / 60);
                label += minutes < 60 ? ` · ${minutes} min` :
                    ` · ${Math.floor(minutes / 60)} h ${minutes % 60} min`;
            } else {
                label += ' · senza scadenza';
            }
        }
        this._summary.label.text = label;
        this._icon.opacity = suspend === OFF ? 140 : suspend === REQUESTED ? 195 : 255;
        if (duration !== undefined) {
            this._duration = Number(duration);
            const index = this._duration === 0 ? 0 : this._duration === 3600 ? 1 : 2;
            this._presets.forEach((item, i) => item.setOrnament(
                i === index ? PopupMenu.Ornament.CHECK : PopupMenu.Ornament.NONE));
        }
    }

    async _run(method, args, showErrors) {
        const lifetime = this._lifetime;
        if (!lifetime)
            return;
        if (this._busy) {
            if (method !== 'PowerStateDetails')
                this._pending = [method, args, showErrors];
            return;
        }
        this._busy = true;
        if (method !== 'PowerStateDetails')
            this._open.setSensitive(false);
        try {
            const result = await call(method, args, lifetime);
            if (this._lifetime !== lifetime)
                return;
            if (method !== 'OpenApp') {
                const state = Array.isArray(result[0]) ? result[0] : result;
                this._updatePower(state);
                this._known = true;
            }
            if (showErrors || !this._actionFailed) {
                this._actionFailed = false;
                this._status.hide();
            }
        } catch (error) {
            if (this._lifetime !== lifetime)
                return;
            if (method === 'PowerStateDetails') {
                this._known = false;
                this._summary.label.text = 'PC attivo · stato non disponibile';
                this._icon.opacity = 140;
                if (!this._actionFailed) {
                    this._status.label.text = 'Servizio Bancha non disponibile';
                    this._status.show();
                }
            } else {
                this._actionFailed = true;
                this._status.label.text = error.message;
                this._status.show();
            }
        } finally {
            if (this._lifetime === lifetime) {
                this._open.setSensitive(true);
                this._busy = false;
                const pending = this._pending;
                this._pending = null;
                if (pending)
                    this._run(...pending);
            }
        }
    }

    disable() {
        this._stopPoll();
        this._lifetime?.cancel();
        this._lifetime = null;
        this._pending = null;
        this._busy = this._known = this._active = this._actionFailed = false;
        this._dialog?.destroy();
        this._dialog = null;
        this._button?.destroy();
        this._button = this._status = this._summary = this._open = this._presets = this._icon = null;
    }
}
