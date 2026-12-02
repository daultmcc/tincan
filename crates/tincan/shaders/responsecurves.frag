#version 440
// Draws the response curves of ResponseGraph.qml (see ResponseCurves.qml): for each channel,
// the line with its halo over the measured range (or, with an uncertainty band, without one),
// the dotted extension beyond it, and the band. The two channels are then blended with each
// other only: added on dark themes, where their colors sum to white, and multiplied on light
// ones, where they multiply to dark grey; halos blend the same way, which softens the change
// where the curves meet or part. Muting partly desaturates and fades the result.
//
// Every pixel finds its distance to each channel's curve, a polyline through the plot points,
// which are evenly spaced in x; only the few segments within reach horizontally can be close
// enough to matter. The line, halo and dots are functions of that distance, so they're
// antialiased exactly and their joins are round.
//
// The curve data is a texture, `curveData`: one column per plot point; for each end of the
// morph (from, to) and channel, rows of gain (dB), SD (dB) and length along the curve (px),
// each value 24-bit fixed point in RGB, read at texel centres. Every value is blended between
// the two ends by `morph`, so a morph changes nothing but that uniform.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 itemSize;       // logical px
    vec4 plotRect;       // x, y, width, height of the plot, logical px
    float gainRange;     // gain axis half-range in dB
    float pointCount;    // plot points
    float morph;         // 0 to 1 (eased): from the first end of the data to the second
    float measuredLo;    // index of the first and last measured points, or -1 without a contour
    float measuredHi;
    vec4 bandFade;       // x of: band invisible, band full (low end); band full, invisible (high)
    float same;          // 1: one curve (left), drawn in leftColor
    float band;          // 1: draw the SD band (and no halo)
    float multiply;      // 0: add the channels (dark themes), 1: multiply them (light)
    float muted;
    float pixelSize;     // logical px per device pixel
    vec4 leftColor;
    vec4 rightColor;
};

layout(binding = 1) uniform sampler2D curveData;

const int REACH = 4;              // segments checked either side of the pixel's column
const float ROWS = 12.0;
const float LINE_HALF = 1.25;     // half the line width
const float HALO_OPACITY = 0.35;  // at the line's edge
const float HALO_SIGMA = 1.5;
const float HALO_REACH = 4.5;
const float DOT_SPACING = 5.5;    // 2.2 line widths
const float BAND_OPACITY = 0.2;
const float PI = 3.14159265;

float decode(float column, float row, float offset, float scale) {
    vec3 t = texture(curveData, vec2((column + 0.5) / pointCount, (row + 0.5) / ROWS)).rgb;
    vec3 b = floor(t * 255.0 + 0.5);
    return (b.r * 65536.0 + b.g * 256.0 + b.b) / scale - offset;
}

float morphed(float i, float row, float offset, float scale) {
    return mix(decode(i, row, offset, scale), decode(i, row + 6.0, offset, scale), morph);
}

float gainAt(float i, float ch) { return morphed(i, ch * 3.0, 512.0, 16384.0); }
float sdAt(float i, float ch) { return morphed(i, ch * 3.0 + 1.0, 512.0, 16384.0); }
float arcAt(float i, float ch) { return morphed(i, ch * 3.0 + 2.0, 0.0, 256.0); }

float yOf(float g) {
    g = clamp(g, -gainRange * 1.2, gainRange * 1.2);
    return plotRect.y + plotRect.w * 0.5 - g / gainRange * plotRect.w * 0.5;
}

float coverage(float signedInside) { return clamp(signedInside / pixelSize + 0.5, 0.0, 1.0); }

float raisedCosine(float t) { return (1.0 - cos(PI * clamp(t, 0.0, 1.0))) * 0.5; }

// One channel's layer at `p`: premultiplied color.
vec4 channel(vec2 p, float ch, vec4 color) {
    float n = pointCount;
    float dx = plotRect.z / (n - 1.0);
    float u = (p.x - plotRect.x) / dx;
    float i0 = floor(u);
    bool hasContour = measuredLo >= 0.0;

    // Nearest point on the polyline: its distance, index (fractional) and length along it.
    float best = 1e9, bestIndex = 0.0, bestArc = 0.0;
    vec2 a = vec2(0.0);
    float arcA = 0.0;
    for (int k = -REACH; k <= REACH + 1; k++) {
        float i = i0 + float(k);
        if (i < 0.0 || i > n - 1.0) continue;
        vec2 b = vec2(plotRect.x + i * dx, yOf(gainAt(i, ch)));
        float arcB = arcAt(i, ch);
        if (k > -REACH && i >= 1.0) {
            vec2 ab = b - a;
            float t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
            float d = length(p - (a + ab * t));
            if (d < best) {
                best = d;
                bestIndex = i - 1.0 + t;
                bestArc = mix(arcA, arcB, t);
            }
        }
        a = b;
        arcA = arcB;
    }

    float lineAlpha;
    bool measured = !hasContour || (bestIndex >= measuredLo && bestIndex <= measuredHi);
    if (measured) {
        lineAlpha = coverage(LINE_HALF - best);
        if (band < 0.5) {
            float e = max(best - LINE_HALF, 0.0);
            float halo = e < HALO_REACH ? HALO_OPACITY * exp(-e * e / (2.0 * HALO_SIGMA * HALO_SIGMA)) : 0.0;
            lineAlpha = lineAlpha + halo * (1.0 - lineAlpha);
        }
    } else {
        // Dots every DOT_SPACING along the curve, from the start of each extension.
        float start = bestIndex < measuredLo ? arcAt(0.0, ch) : arcAt(measuredHi, ch);
        float along = bestArc - start;
        along -= floor(along / DOT_SPACING + 0.5) * DOT_SPACING;
        lineAlpha = coverage(LINE_HALF - length(vec2(best, along)));
    }

    float bandAlpha = 0.0;
    if (band > 0.5 && hasContour && u >= 0.0 && u <= n - 1.0) {
        float j = min(i0, n - 2.0), f = u - j;
        float g0 = gainAt(j, ch), g1 = gainAt(j + 1.0, ch);
        float s0 = sdAt(j, ch), s1 = sdAt(j + 1.0, ch);
        float top0 = yOf(g0 + s0), top1 = yOf(g1 + s1), bottom0 = yOf(g0 - s0), bottom1 = yOf(g1 - s1);
        float top = mix(top0, top1, f), bottom = mix(bottom0, bottom1, f);
        // Vertical distances to the edges, scaled to distances across them, so steep edges are
        // smoothed as much as flat ones.
        float topSlope = (top1 - top0) / dx, bottomSlope = (bottom1 - bottom0) / dx;
        float topScale = inversesqrt(1.0 + topSlope * topSlope);
        float bottomScale = inversesqrt(1.0 + bottomSlope * bottomSlope);
        float fade = p.x < bandFade.y ? raisedCosine((p.x - bandFade.x) / (bandFade.y - bandFade.x))
                   : p.x > bandFade.z ? raisedCosine((bandFade.w - p.x) / (bandFade.w - bandFade.z)) : 1.0;
        bandAlpha = BAND_OPACITY * fade * min(coverage((p.y - top) * topScale), coverage((bottom - p.y) * bottomScale));
    }

    float alpha = lineAlpha + bandAlpha * (1.0 - lineAlpha);
    return vec4(color.rgb * alpha, alpha);
}

void main() {
    vec2 p = qt_TexCoord0 * itemSize;
    if (p.x < plotRect.x || p.x > plotRect.x + plotRect.z || p.y < plotRect.y || p.y > plotRect.y + plotRect.w) {
        fragColor = vec4(0.0);
        return;
    }
    vec4 l = channel(p, 0.0, leftColor);
    vec4 r = same > 0.5 ? vec4(0.0) : channel(p, 1.0, rightColor);
    vec4 added = min(l + r, vec4(1.0));
    vec4 multiplied = l * r + l * (1.0 - r.a) + r * (1.0 - l.a);
    vec4 c = mix(added, multiplied, multiply);
    float luma = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    c.rgb = mix(c.rgb, vec3(luma), 0.4 * muted);
    fragColor = c * (1.0 - 0.5 * muted) * qt_Opacity;
}
