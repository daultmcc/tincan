import QtQuick
import QtQuick.Controls

// Switches every graph between the filters' response and the selected contour plus the response
// (DESIGN.md, Contours). One setting shared by all windows.
StateSwitch {
    required property var app

    labels: ["Contour view", "Filter view"]
    text: app.contourView ? "Contour view" : "Filter view"
    checked: app.contourView
    enabled: app.contourId !== ""
    onToggled: app.enableContourView(checked)
    ToolTip.visible: hovered
    ToolTip.delay: enabled ? 800 : 0
    ToolTip.text: enabled ? "Show the selected contour with the active presets applied: the response you end up hearing"
                          : "Select a contour on the main window to use contour view"
}
