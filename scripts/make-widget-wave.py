#!/usr/bin/env python3
"""Draws the wave on the Android widgets, as vector files: python3 scripts/make-widget-wave.py

Three hills for each kind of widget, in white; Widgets.kt gives them the cover's colours. They
are files, not pictures that Sono paints, because Android hands a widget's pictures to the home
screen again with every little change, and megabytes of that make it stutter. The shapes are
like the ones in WavePaint.kt.
"""
from math import cos, pi, sin
from pathlib import Path

RES = Path(__file__).resolve().parent.parent / "app/src-tauri/gen/android/app/src/main/res"
NS = 'xmlns:android="http://schemas.android.com/apk/res/android"'

# how big the wave is on a usual widget of that kind (dp), and how strong
KINDS = {"row": (340, 60, 0.68), "card": (340, 133, 0.95), "cover": (165, 91, 0.68)}
# whole numbers of swells in one round, so the end meets the beginning; then where they start,
# how high the middle is and how far they swing
HILLS = [(1, 2, 0.05, 0.56, 0.27), (1, 3, 0.4, 0.44, 0.23), (2, 3, 0.75, 0.32, 0.18)]
SPEEDS = ["back", "mid", "front"]
LINE = 1.5


def crest(hill, w, h):
    """The top of a hill, two rounds long and a bit past both ends: its path and its highest point."""
    slow, fast, shift, middle, swing = hill
    up = lambda x: middle + swing * (0.62 * sin(2 * pi * (slow * x + shift)) + 0.38 * sin(2 * pi * (fast * x + shift * 1.7)))
    slope = lambda x: swing * 2 * pi * (0.62 * slow * cos(2 * pi * (slow * x + shift)) + 0.38 * fast * cos(2 * pi * (fast * x + shift * 1.7)))
    n, step = 48, 2 / 48
    xs = [i * step for i in range(-1, n + 2)]
    at = lambda x, y: f"{x * w:.1f},{h - y * h:.2f}"
    path = "M" + at(xs[0], up(xs[0]))
    for a, b in zip(xs, xs[1:]):
        path += "C" + " ".join((at(a + step / 3, up(a) + slope(a) * step / 3), at(b - step / 3, up(b) - slope(b) * step / 3), at(b, up(b))))
    return path, max(map(up, xs)) * h, xs[0] * w, xs[-1] * w


def vector(w, h, inside):
    return f'''<?xml version="1.0" encoding="utf-8"?>
<!-- made by scripts/make-widget-wave.py -->
<vector {NS} xmlns:aapt="http://schemas.android.com/aapt"
    android:width="{w * 2}dp" android:height="{h}dp" android:viewportWidth="{w * 2}" android:viewportHeight="{h}">
{inside}</vector>
'''


def line(path, wide, alpha):
    return f'    <path android:strokeColor="#{round(alpha):02X}FFFFFF" android:strokeWidth="{LINE * wide:.2f}" android:strokeLineJoin="round" android:pathData="{path}" />\n'


for kind, (w, h, strong) in KINDS.items():
    for i, hill in enumerate(HILLS):
        path, high, left, right = crest(hill, w, h)
        stops = "".join(f'<item android:offset="{o}" android:color="#{round(a * strong):02X}FFFFFF" />' for o, a in ((0, 175), (0.55, 70), (1, 0)))
        body = f'''    <path android:pathData="{path}L{right:.1f},{h}L{left:.1f},{h}Z">
        <aapt:attr name="android:fillColor">
            <gradient android:type="linear" android:startX="0" android:startY="{h - high:.2f}" android:endX="0" android:endY="{h}">{stops}</gradient>
        </aapt:attr>
    </path>
'''
        for wide, alpha in ((7, 16), (4.4, 26), (2.4, 44), (1, 245)):
            body += line(path, wide, alpha * strong)
        (RES / f"drawable/widget_hill_{kind}_{i}.xml").write_text(vector(w, h, body))
        # (its brightest line, a bit whiter than the cover's colour)
        (RES / f"drawable/widget_crest_{kind}_{i}.xml").write_text(vector(w, h, line(path, 1, 0.4 * 255)))
    for name in ("moving", "still"):
        out = f'''<?xml version="1.0" encoding="utf-8"?>
<!-- made by scripts/make-widget-wave.py. Three hills, each twice as wide as the widget and the
     same after half its length. The launcher slides them along itself, on every frame the
     screen draws, and makes them taller or lower when Sono switches them on or off. -->
<FrameLayout {NS} android:layout_width="match_parent" android:layout_height="match_parent">
'''
        for i, speed in enumerate(SPEEDS):
            move = f' android:layoutAnimation="@anim/widget_wave_{speed}_start" android:stateListAnimator="@animator/widget_hill"' if name == "moving" else ""
            out += f'''    <LinearLayout android:id="@+id/widget_l{i}" android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="horizontal" android:baselineAligned="false" android:weightSum="1"{move}>
        <ImageView android:id="@+id/widget_s{i}" android:layout_width="0dp" android:layout_height="match_parent" android:layout_weight="2" android:scaleType="fitXY" android:src="@drawable/widget_hill_{kind}_{i}" android:foreground="@drawable/widget_crest_{kind}_{i}" android:importantForAccessibility="no" />
    </LinearLayout>
'''
        (RES / f"layout-v31/widget_strips_{kind}_{name}.xml").write_text(out + "</FrameLayout>\n")
