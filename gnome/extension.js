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
        this._button.add_child(new St.Icon({
            gicon: new Gio.FileIcon({file: this.dir.get_child('icon.png')}),
            style_class: 'system-status-icon',
        }));
        this._status = new PopupMenu.PopupMenuItem('', {reactive: false});
        this._status.hide();
        this._power = new PopupMenu.PopupSubMenuMenuItem('PC attivo · …');
        this._button.menu.addMenuItem(this._power);
        this._power.menu.addAction('1 ora', () => this._setPower(true, 3600));
        this._power.menu.addAction('Senza scadenza', () => this._setPower(true, 0));
        this._power.menu.addAction('Durata personalizzata…', () => this._askDuration());
        this._off = this._power.menu.addAction('Disattiva', () => this._setPower(false, 0));
        this._off.setSensitive(false);
        this._button.menu.addMenuItem(this._status);
        this._open = this._button.menu.addAction('Apri app', () => this._run('OpenApp', null, true));
        this._button.menu.connect('open-state-changed', (_, open) => {
            if (open) {
                this._status.hide();
                this._run('PowerState', null, true);
                this._poll = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 2, () => {
                    this._run('PowerState', null, false);
                    return GLib.SOURCE_CONTINUE;
                });
            } else {
                this._stopPoll();
            }
        });
        Main.panel.addToStatusArea(this.uuid, this._button);
    }

    _stopPoll() {
        if (this._poll) {
            GLib.Source.remove(this._poll);
            this._poll = 0;
        }
    }

    _setPower(enabled, seconds) {
        this._run('SetPower', new GLib.Variant('(bt)', [enabled, seconds]), true);
    }

    _askDuration() {
        this._button.menu.close();
        if (this._dialog)
            return;

        const dialog = new ModalDialog.ModalDialog();
        this._dialog = dialog;
        const entry = new St.Entry({hint_text: 'Minuti', can_focus: true,
            style_class: 'modal-dialog-password-entry'});
        const error = new St.Label({text: ''});
        dialog.contentLayout.add_child(new St.Label({text: 'Per quanti minuti lasciare attivo il PC?'}));
        dialog.contentLayout.add_child(entry);
        dialog.contentLayout.add_child(error);
        const confirm = () => {
            const text = entry.get_text().trim();
            const minutes = Number(text);
            if (!/^\d+$/.test(text) || !Number.isSafeInteger(minutes) ||
                minutes < 1 || minutes > 10080) {
                error.text = 'Inserisci un numero intero positivo di minuti.';
                return;
            }
            dialog.close();
            this._setPower(true, minutes * 60);
        };
        dialog.setButtons([
            {label: 'Annulla', action: () => dialog.close(), key: Clutter.KEY_Escape},
            {label: 'Attiva', action: confirm, default: true},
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
        const [suspend, screen, screenPreference, remaining] = state;
        const seconds = Number(remaining);
        if (state.length !== 4 || ![0, 1, 2].includes(suspend) ||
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
        this._power.label.text = label;
    }

    async _run(method, args, showErrors) {
        const lifetime = this._lifetime;
        if (!lifetime)
            return;
        if (this._busy) {
            if (method !== 'PowerState')
                this._pending = [method, args, showErrors];
            return;
        }
        this._busy = true;
        if (method !== 'PowerState')
            this._open.setSensitive(false);
        // Background polling leaves the submenu open. Only explicit changes lock it.
        if (method === 'SetPower')
            this._power.setSensitive(false);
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
            if (method === 'PowerState') {
                this._known = false;
                this._power.label.text = 'PC attivo · stato non disponibile';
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
                this._off.setSensitive(this._known && this._active);
                this._power.setSensitive(true);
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
        this._button = this._status = this._power = this._off = this._open = null;
    }
}
