import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A switch whose label names its current state. It reserves the width of its longest label,
// so changing state doesn't shift the surrounding layout.
Switch {
    id: root

    // Every label the switch can show.
    property var labels: []

    FontMetrics { id: metrics; font: root.font }

    readonly property real labelWidth:
        labels.reduce(function(w, label) { return Math.max(w, metrics.advanceWidth(label)); }, 0)

    // The style's own width for the current label, widened by how much longer the longest label
    // is, plus a pixel so rounding can't make a style that wraps labels (KDE's) break it.
    implicitWidth: Math.max(implicitIndicatorWidth, implicitContentWidth) + leftPadding + rightPadding
                   + Math.ceil(labelWidth - metrics.advanceWidth(text)) + 1
    // In a layout, never squeezed below that (the label would wrap instead).
    Layout.minimumWidth: implicitWidth
}
