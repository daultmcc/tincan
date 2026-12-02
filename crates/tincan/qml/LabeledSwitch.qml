import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A switch with its label before it, for settings named by the label (unlike StateSwitch, whose
// label shows the state). Clicking the label toggles it too. The switch always shows `checked`;
// a click only requests a change, through `toggled`.
RowLayout {
    id: root

    property alias text: label.text
    property bool checked: false
    property string toolTip
    property int toolTipDelay: 800
    readonly property alias hovered: hover.hovered

    // The user asked for the switch to be `on`.
    signal toggled(bool on)

    spacing: 6

    HoverHandler { id: hover }
    ToolTip.visible: hovered && toolTip !== ""
    ToolTip.delay: toolTipDelay
    ToolTip.text: toolTip

    Label {
        id: label
        opacity: root.enabled ? 1 : 0.5
        TapHandler {
            onTapped: root.toggled(!root.checked)
        }
    }

    Switch {
        id: toggle
        padding: 0
        checked: root.checked
        onToggled: {
            var on = checked;
            // Clicking sets `checked` directly; restore the binding before reporting.
            checked = Qt.binding(function() { return root.checked; });
            root.toggled(on);
        }
    }
}
