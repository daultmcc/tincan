import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Switches every graph between the filters' response and the selected contour plus the response
// (DESIGN.md, Contours), and whether contour view draws the contour's ±1 SD band. Both settings
// are shared by all windows.
RowLayout {
    required property var app

    spacing: 16

    LabeledSwitch {
        // Only in contour view, and only for a contour that has SDs.
        visible: app.contourView && app.contourHasSd
        text: "Show uncertainty"
        checked: app.showUncertainty
        onToggled: (on) => app.enableUncertainty(on)
        toolTip: "Shade a band one standard deviation either side of the measurement"
    }

    LabeledSwitch {
        text: "Show measured response"
        checked: app.contourView
        enabled: app.contourId !== ""
        onToggled: (on) => app.enableContourView(on)
        toolTipDelay: enabled ? 800 : 0
        toolTip: enabled ? "Show the selected measurement with the active presets applied: the response you end up hearing"
                         : "Select a measurement on the main window to show the measured response"
    }
}
