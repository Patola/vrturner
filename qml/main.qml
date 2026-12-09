// SPDX-License-Identifier: GPL-3.0-or-later
//
// vrturner's window: small, and with big targets so it is easy to use with a
// laser pointer through WayVR's desktop view.

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import vrturner

ApplicationWindow {
    id: win
    visible: true
    width: 380
    height: 260
    minimumWidth: 320
    minimumHeight: 240
    title: "vrturner"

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

    Timer {
        interval: 1500
        running: t.snapshot !== ""
        onTriggered: {
            page.grabToImage(function (r) {
                console.log("snapshot saved:", r.saveToFile(t.snapshot), t.snapshot)
                Qt.quit()
            })
        }
    }

    Rectangle {
        id: page
        anchors.fill: parent
        color: win.palette.window

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Rectangle {
                width: 12
                height: 12
                radius: 6
                color: !t.connected ? "#9e9e9e" : !t.enabled ? "#c62828" : t.turning ? "#66bb6a" : "#2e7d32"
            }
            Label {
                text: t.status
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
        }

        Label {
            text: t.game
            font.bold: true
            elide: Text.ElideRight
            Layout.fillWidth: true
        }

        Button {
            text: t.enabled ? "Turning: ON" : "Turning: OFF"
            highlighted: t.enabled
            palette.button: highlighted ? win.palette.highlight : win.palette.button
            palette.buttonText: highlighted ? win.palette.highlightedText : win.palette.buttonText
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            onClicked: t.toggle()
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Button {
                text: "Smooth"
                highlighted: !t.snap
                palette.button: highlighted ? win.palette.highlight : win.palette.button
                palette.buttonText: highlighted ? win.palette.highlightedText : win.palette.buttonText
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                onClicked: t.choose(false)
            }
            Button {
                text: "Snap"
                highlighted: t.snap
                palette.button: highlighted ? win.palette.highlight : win.palette.button
                palette.buttonText: highlighted ? win.palette.highlightedText : win.palette.buttonText
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                onClicked: t.choose(true)
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Button {
                text: "−"
                font.pixelSize: 20
                Layout.preferredWidth: 60
                Layout.preferredHeight: 40
                onClicked: t.step(-1)
            }
            Label {
                text: t.value
                font.pixelSize: 22
                horizontalAlignment: Text.AlignHCenter
                Layout.fillWidth: true
            }
            Button {
                text: "+"
                font.pixelSize: 20
                Layout.preferredWidth: 60
                Layout.preferredHeight: 40
                onClicked: t.step(1)
            }
        }
    }
    }
}
