import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts

// "Manage presets" and "Manage measurements": delete, rename, import and export, and for presets
// edit (DESIGN.md, Main window).
Dialog {
    id: root

    required property var app
    // "preset" or "contour".
    property string kind: "preset"
    readonly property bool isPreset: kind === "preset"
    // What the user sees the kind called.
    readonly property string noun: isPreset ? "preset" : "measurement"
    readonly property string kindTitle: isPreset ? "Preset" : "Measurement"
    property var items: JSON.parse(isPreset ? app.presets : app.contours)
    property int current: -1
    readonly property var currentItem: current >= 0 && current < items.length ? items[current] : null
    // Import waiting on a name decision.
    property string pendingImport: ""

    title: "Manage " + noun + "s"
    modal: true
    width: Math.min(560, parent ? parent.width - 40 : 560)
    height: Math.min(520, parent ? parent.height - 40 : 520)
    anchors.centerIn: parent

    onItemsChanged: if (current >= items.length) current = items.length - 1

    function doImport(path, name, replace) {
        var result = JSON.parse(isPreset ? app.importPreset(path, name, replace)
                                         : app.importContour(path, name, replace));
        if (result.nameTaken !== undefined) {
            pendingImport = path;
            conflictName.text = result.nameTaken;
            conflictDialog.existing = result.nameTaken;
            conflictDialog.open();
        } else if (result.error !== undefined) {
            errorText.text = result.error;
            errorDialog.open();
        } else {
            pendingImport = "";
        }
    }

    contentItem: ColumnLayout {
        spacing: 8

        Frame {
            Layout.fillWidth: true
            Layout.fillHeight: true
            padding: 1

            ListView {
                id: list
                anchors.fill: parent
                clip: true
                model: root.items
                currentIndex: root.current
                ScrollBar.vertical: ScrollBar { id: listScroll }
                // Row width: clear of the scroll bar while it's showing.
                readonly property real rowWidth:
                    width - (contentHeight > height ? listScroll.implicitWidth + 4 : 0)

                delegate: ItemDelegate {
                    required property var modelData
                    required property int index
                    width: list.rowWidth
                    highlighted: index === root.current
                    text: modelData.name + (modelData.loaded ? "   (loaded)" : modelData.selected ? "   (selected)" : "")
                    onClicked: root.current = index
                    onDoubleClicked: if (root.isPreset) root.app.openEditor(modelData.id)
                }

                Label {
                    anchors.centerIn: parent
                    visible: root.items.length === 0
                    text: root.isPreset ? "No saved presets" : "No measurements. Import one, or export one from Flatiron."
                    opacity: 0.6
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Button {
                text: "Edit"
                visible: root.isPreset
                enabled: root.currentItem !== null
                onClicked: root.app.openEditor(root.currentItem.id)
            }
            Button {
                text: "Rename…"
                enabled: root.currentItem !== null
                onClicked: { renameField.text = root.currentItem.name; renameDialog.open(); }
            }
            Button {
                text: "Delete…"
                enabled: root.currentItem !== null
                onClicked: deleteDialog.open()
            }
            Item { Layout.fillWidth: true }
            Button {
                text: "Import…"
                onClicked: importFileDialog.open()
            }
            Button {
                text: "Export…"
                enabled: root.currentItem !== null
                onClicked: {
                    exportFileDialog.selectedFile = "file://" + encodeURI(root.currentItem.id) + ".toml";
                    exportFileDialog.open();
                }
            }
        }
    }

    Dialog {
        id: renameDialog
        width: 360
        title: "Rename " + root.noun
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.Ok | Dialog.Cancel
        TextField {
            id: renameField
            width: parent.width
            selectByMouse: true
            onAccepted: renameDialog.accept()
        }
        onOpened: { renameField.forceActiveFocus(); renameField.selectAll(); }
        onAccepted: root.isPreset ? root.app.renamePreset(root.currentItem.id, renameField.text)
                                  : root.app.renameContour(root.currentItem.id, renameField.text)
    }

    Dialog {
        id: deleteDialog
        width: 420
        title: "Delete " + root.noun
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.Yes | Dialog.No
        Label {
            width: parent.width
            wrapMode: Text.Wrap
            text: {
                var p = root.currentItem;
                if (!p) return "";
                var s = "Delete “" + p.name + "”? This can't be undone.";
                if (p.selected)
                    s += "\n\nIt's the selected measurement; the measured response will be hidden.";
                else if (p.loaded && p.editing)
                    s += "\n\nIt will be unloaded and its edit window closed.";
                else if (p.loaded)
                    s += "\n\nIt will be unloaded.";
                else if (p.editing)
                    s += "\n\nIts edit window will be closed.";
                return s;
            }
        }
        onAccepted: root.isPreset ? root.app.deletePreset(root.currentItem.id)
                                  : root.app.deleteContour(root.currentItem.id)
    }

    Dialog {
        id: conflictDialog
        width: 460
        property string existing
        title: root.kindTitle + " already exists"
        modal: true
        anchors.centerIn: parent
        ColumnLayout {
            width: parent.width
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: "A " + root.noun + " named “" + conflictDialog.existing + "” already exists. Import it under another name, or replace the existing one?"
            }
            TextField {
                id: conflictName
                Layout.fillWidth: true
                selectByMouse: true
            }
        }
        footer: DialogButtonBox {
            Button {
                text: "Import as new name"
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
                onClicked: { conflictDialog.close(); root.doImport(root.pendingImport, conflictName.text, false); }
            }
            Button {
                text: "Replace"
                DialogButtonBox.buttonRole: DialogButtonBox.DestructiveRole
                onClicked: { conflictDialog.close(); root.doImport(root.pendingImport, "", true); }
            }
            Button {
                text: "Cancel"
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
                onClicked: { conflictDialog.close(); root.pendingImport = ""; }
            }
        }
    }

    Dialog {
        id: errorDialog
        width: 420
        title: "Couldn't import"
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.Ok
        Label { id: errorText; width: parent.width; wrapMode: Text.Wrap }
    }

    FileDialog {
        id: importFileDialog
        title: "Import " + root.noun
        fileMode: FileDialog.OpenFile
        nameFilters: root.isPreset ? ["TinCan presets (*.toml)", "All files (*)"]
                                   : ["Measurements (*.toml *.csv *.txt)", "All files (*)"]
        onAccepted: root.doImport(selectedFile.toString(), "", false)
    }

    FileDialog {
        id: exportFileDialog
        title: "Export " + root.noun
        fileMode: FileDialog.SaveFile
        defaultSuffix: "toml"
        nameFilters: [root.isPreset ? "TinCan presets (*.toml)" : "TinCan measurements (*.toml)"]
        onAccepted: root.isPreset ? root.app.exportPreset(root.currentItem.id, selectedFile.toString())
                                  : root.app.exportContour(root.currentItem.id, selectedFile.toString())
    }
}
