// SPDX-License-Identifier: GPL-3.0-or-later
//
// vrturner --tray: a tray icon instead of the window, with the same things in
// its menu: what vrturner is connected to and the running game, turning on
// or off, smooth or snap, and the speed or snap angle. On KDE Plasma (and
// other desktops with a StatusNotifier tray) Qt exports the menu over D-Bus.

import QtQuick
import Qt.labs.platform as Platform
import vrturner

// A plain Item holds the parts: SystemTrayIcon takes no child objects.
// Without a window, nothing of the Item is shown.
Item {
    id: root

    TurnerUi { id: t }

    Timer {
        interval: 200
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            t.refresh()
            if (t.quitting)
                Qt.quit()
        }
    }

    // The speeds (smooth) or snap angles (snap) as radio items in the menu
    // itself, after the "Speed" / "Snap angle" heading. Not a submenu: QML
    // completes a child before its parent, so a submenu is made before the
    // tray menu and falls back to a Qt Widgets menu, which the D-Bus tray
    // (KDE Plasma) can't show.
    readonly property int presetsAt: 9   // status, game, -, Turning, -, Smooth, Snap, -, heading
    Platform.MenuItemGroup { id: presetGroup; exclusive: true }
    Instantiator {
        model: t.presets
        delegate: Platform.MenuItem {
            id: preset
            required property int index
            required property string modelData
            text: modelData
            checkable: true
            // (t is gone for a moment while quitting)
            checked: t && index === t.presetIndex
            group: presetGroup
            onTriggered: { t.choosePreset(index); root.relink(preset, () => t && preset.index === t.presetIndex) }
        }
        onObjectAdded: (index, object) => trayMenu.insertItem(root.presetsAt + index, object)
        onObjectRemoved: (index, object) => trayMenu.removeItem(object)
    }

    // A checkable item flips its own check mark when clicked, which would
    // cut it loose from the turner's state; put the link back after acting.
    function relink(item, value) {
        item.checked = Qt.binding(value)
    }

Platform.SystemTrayIcon {
    id: tray
    visible: true
    // The installed theme icon; the built-in copy when running from a build.
    icon.name: "vrturner"
    icon.source: "qrc:/qt/qml/vrturner/data/icons/hicolor/64x64/apps/vrturner.png"
    tooltip: "vrturner: " + (t.enabled ? "turning on, " + (t.snap ? "snap " : "smooth ") + t.value
                                       : "turning off")
             + "\n" + t.status + "\n" + t.game

    menu: Platform.Menu {
        id: trayMenu
        Platform.MenuItem { text: t.status; enabled: false }
        Platform.MenuItem { text: t.game; enabled: false }

        Platform.MenuSeparator {}

        Platform.MenuItem {
            id: turning
            text: qsTr("Turning")
            checkable: true
            checked: t.enabled
            onTriggered: { t.toggle(); root.relink(turning, () => t.enabled) }
        }

        Platform.MenuSeparator {}

        Platform.MenuItemGroup { id: modes; exclusive: true }
        Platform.MenuItem {
            id: smooth
            text: qsTr("Smooth")
            checkable: true
            checked: !t.snap
            group: modes
            onTriggered: { t.choose(false); root.relink(smooth, () => !t.snap); root.relink(snap, () => t.snap) }
        }
        Platform.MenuItem {
            id: snap
            text: qsTr("Snap")
            checkable: true
            checked: t.snap
            group: modes
            onTriggered: { t.choose(true); root.relink(smooth, () => !t.snap); root.relink(snap, () => t.snap) }
        }

        Platform.MenuSeparator {}
        Platform.MenuItem { text: t.snap ? qsTr("Snap angle") : qsTr("Speed"); enabled: false }
        // (the presets go here)

        Platform.MenuSeparator {}

        Platform.MenuItem {
            text: qsTr("Quit")
            onTriggered: Qt.quit()
        }
    }
}
}
