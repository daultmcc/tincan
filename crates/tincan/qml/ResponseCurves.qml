import QtQuick
import QtQuick.Window

// The response curves of ResponseGraph.qml, drawn on the GPU by shaders/responsecurves.frag:
// each channel's line with its halo (or the uncertainty band), the dotted extension beyond a
// contour's measured range, the two channels blended with each other, and muting.
//
// The morph happens in the shader: `from` and `to` (curves as ResponseGraph's `curves`) are
// packed into a small data texture only when they change, and each frame only `morph` (0 to 1,
// already eased) changes, so a morph costs no JavaScript work, allocation or upload per frame.
Item {
    id: root
    required property var graph
    property var from: null
    property var to: null
    property real morph: 1
    property bool showBand: true
    property bool muted: false

    readonly property int points: graph.frequencies.length
    readonly property int rows: 12
    // Either end, for what doesn't morph (whether there's a contour, and its measured range).
    readonly property var either: to || from

    function refresh() { dataCanvas.requestPaint(); }

    onFromChanged: refresh()
    onToChanged: refresh()
    // A hidden canvas doesn't paint, and a request made then can be lost.
    onVisibleChanged: refresh()
    Connections {
        target: root.graph
        // Lengths along the curves are in pixels at the target gain range (not the animated
        // one, so they aren't repacked every frame of an axis change).
        function onRangeChanged() { root.refresh(); }
        function onPlotWidthChanged() { root.refresh(); }
        function onPlotHeightChanged() { root.refresh(); }
    }

    // Data texture (see the shader), one pixel per value, 24-bit fixed point in RGB. Rows: for each end (from,
    // to) and channel, gain (dB), SD (dB) and length along the curve (px): row = end * 6 +
    // channel * 3 + field.
    Canvas {
        id: dataCanvas
        width: Math.max(1, root.points)
        height: root.rows
        renderTarget: Canvas.Image
        canvasSize: Qt.size(width, height)
        // At a display scale above 1 the canvas scales its pixels up; unsmoothed, each value
        // becomes a block of identical pixels instead of mixing neighbouring values' bytes, and
        // the texture below (one texel per value) takes one of them.
        smooth: false
        antialiasing: false
        // Reused, so packing allocates nothing.
        property var image: null
        onPaint: {
            var ctx = getContext("2d");
            var n = root.points;
            if (!root.either || n < 2) return;
            if (!image || image.width !== n) image = ctx.createImageData(n, root.rows);
            var px = image.data;
            var g = root.graph, dx = g.plotWidth / (n - 1);
            var half = g.plotHeight / 2, range = g.range;
            function put(o, v, scale) {
                var e = Math.max(0, Math.min(16777215, Math.round(v * scale)));
                px[o] = e >> 16;
                px[o + 1] = (e >> 8) & 255;
                px[o + 2] = e & 255;
                px[o + 3] = 255;
            }
            function pack(end, curves) {
                for (var ch = 0; ch < 2; ch++) {
                    var curve = ch === 0 ? curves.left : curves.right;
                    var sd = curves.sd ? (ch === 0 ? curves.sd.left : curves.sd.right) : null;
                    var base = (end * 6 + ch * 3) * n * 4, arc = 0, py = 0;
                    for (var i = 0; i < n; i++) {
                        var v = curve[i];
                        var y = -Math.max(-range * 1.2, Math.min(range * 1.2, v)) / range * half;
                        if (i > 0) arc += Math.sqrt(dx * dx + (y - py) * (y - py));
                        py = y;
                        put(base + i * 4, v + 512, 16384);
                        put(base + (n + i) * 4, (sd ? sd[i] : 0) + 512, 16384);
                        put(base + (2 * n + i) * 4, arc, 256);
                    }
                }
            }
            pack(0, root.from || root.to);
            pack(1, root.to || root.from);
            // With the dirty rectangle given: Qt 6.12's three-argument form draws nothing.
            ctx.putImageData(image, 0, 0, 0, 0, n, root.rows);
        }
    }

    ShaderEffect {
        anchors.fill: parent
        visible: !!root.either && root.points > 1
        // One texel per value at any display scale (the shader reads texel centres).
        property var curveData: ShaderEffectSource {
            sourceItem: dataCanvas
            hideSource: true
            smooth: false
            textureSize: Qt.size(root.points, root.rows)
        }
        property size itemSize: Qt.size(width, height)
        property rect plotRect: Qt.rect(root.graph.leftMargin, root.graph.topMargin, root.graph.plotWidth, root.graph.plotHeight)
        property real gainRange: root.graph.shownRange
        property real pointCount: root.points
        property real morph: root.morph
        readonly property var measured: {
            var f = root.from, t = root.to;
            return (t && t.measured) || (f && f.measured) || null;
        }
        readonly property var m: measured ? root.graph.indicesWithin(measured) : null
        property real measuredLo: m ? m[0] : -1
        property real measuredHi: m ? m[1] : -1
        property vector4d bandFade: {
            var g = root.graph, f = root.from, t = root.to;
            if (!measured) return Qt.vector4d(0, 0, 0, 0);
            var ease = t && t.ease !== undefined ? t.ease : f.ease;
            var e = Math.pow(2, ease);
            return Qt.vector4d(g.xOf(measured[0] / e), g.xOf(measured[0]), g.xOf(measured[1]), g.xOf(measured[1] * e));
        }
        readonly property bool single: (root.from ? !!root.from.same : true) && (root.to ? !!root.to.same : true)
        property real same: single ? 1 : 0
        property real band: root.showBand && measured && ((root.from && root.from.sd) || (root.to && root.to.sd)) ? 1 : 0
        property real multiply: root.graph.darkTheme ? 0 : 1
        property real muted: root.muted ? 1 : 0
        Behavior on muted { NumberAnimation { duration: 75 } }
        property real pixelSize: 1 / Screen.devicePixelRatio
        property color leftColor: single ? root.graph.palette.text : root.graph.channelColors[0]
        property color rightColor: root.graph.channelColors[1]
        fragmentShader: "qrc:/qt/qml/org/tincan/shaders/responsecurves.frag.qsb"
    }
}
