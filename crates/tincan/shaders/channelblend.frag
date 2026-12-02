#version 440
// Blends the left and right channel layers of ResponseGraph.qml with each other: added on
// dark themes, multiplied on light ones. Both layers and the output are premultiplied.
// `muted` (0 to 1) shows the curves as not heard: partly desaturated, so the channels can
// still be told apart, and faded.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float multiply;
    float muted;
};

layout(binding = 1) uniform sampler2D leftLayer;
layout(binding = 2) uniform sampler2D rightLayer;

void main() {
    vec4 a = texture(leftLayer, qt_TexCoord0);
    vec4 b = texture(rightLayer, qt_TexCoord0);
    // Plus: the sum, clamped. Multiply (premultiplied, as in the W3C compositing spec): where
    // only one layer covers a pixel it shows unchanged, where both do their colors multiply, and
    // the coverage is the union of both.
    vec4 added = min(a + b, vec4(1.0));
    vec4 multiplied = a * b + a * (1.0 - b.a) + b * (1.0 - a.a);
    vec4 c = mix(added, multiplied, multiply);
    float luma = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    c.rgb = mix(c.rgb, vec3(luma), 0.4 * muted);
    fragColor = c * (1.0 - 0.5 * muted) * qt_Opacity;
}
