// Device-type glyphs, the single source of truth for the tiny type badge.
//
// tools/build-type-marks.mjs rasterises these polygons into
// app/src-tauri/src/type_marks.rs, the masks the tray icon draws. The shapes are
// authored on a 24 x 24 grid and drawn as OUTLINES: a filled silhouette turns
// into a featureless blob once the badge is 22 px or smaller, while a 2 px
// outline keeps the parts that identify the device (the mouse buttons and wheel,
// the keyboard key rows, the headset band and cups, the controller grips, the
// receiver plug).
//
// Coordinates are [x, y] pairs on the 24 grid. Several polygons per glyph are
// filled with the nonzero winding rule, so an inner polygon wound the other way
// punches a hole and turns a box into an outline.

/** Corner radius never exceeds half of the shorter side. */
function radius(x0, y0, x1, y1, r) {
  return Math.max(0.6, Math.min(r, Math.min(x1 - x0, y1 - y0) / 2));
}

/** A rounded rectangle as a polygon, six segments per corner, clockwise. */
export function rounded(x0, y0, x1, y1, r, segments = 6) {
  const value = radius(x0, y0, x1, y1, r);
  const points = [];
  const arc = (cx, cy, from) => {
    for (let i = 0; i <= segments; i += 1) {
      const angle = from + (Math.PI / 2) * (i / segments);
      points.push([cx + value * Math.cos(angle), cy + value * Math.sin(angle)]);
    }
  };
  arc(x1 - value, y0 + value, -Math.PI / 2);
  arc(x1 - value, y1 - value, 0);
  arc(x0 + value, y1 - value, Math.PI / 2);
  arc(x0 + value, y0 + value, Math.PI);
  return points;
}

function box(x0, y0, x1, y1) {
  return [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
}

/** A circle as a polygon, clockwise. */
function circle(cx, cy, r, segments = 20) {
  const points = [];
  for (let i = 0; i < segments; i += 1) {
    const angle = (Math.PI * 2 * i) / segments;
    points.push([cx + r * Math.cos(angle), cy + r * Math.sin(angle)]);
  }
  return points;
}

/** Reverse a contour so the nonzero rule treats it as a hole. */
function hole(contour) {
  return contour.slice().reverse();
}

/** The two contours that make one outlined rounded box. */
function outline(x0, y0, x1, y1, r, stroke) {
  return [
    rounded(x0, y0, x1, y1, r),
    hole(rounded(x0 + stroke, y0 + stroke, x1 - stroke, y1 - stroke, Math.max(0.6, r - stroke))),
  ];
}

/**
 * Badge boxes in pixels. Two sizes, because the tray canvas is 32 px on a high-DPI
 * taskbar and 24 px at 100%: 13 px next to a 20 px mark, 10 px next to 15 px.
 * The masks are rasterised per size, never scaled at paint time.
 */
export const TYPE_SIZES = [13, 10];

/**
 * One entry per device type in app/data/devices.seed.json, in the order the Rust
 * table stores them.
 */
export const GLYPHS = [
  {
    id: 'MOUSE',
    polys: [
      ...outline(8.0, 3.2, 16.0, 20.8, 3.8, 1.8),
      box(11.1, 6.4, 12.9, 10.4),
      box(11.55, 3.4, 12.45, 8.6),
    ],
  },
  {
    id: 'KEYBOARD',
    polys: [
      ...outline(1.8, 7.4, 22.2, 16.6, 2.0, 1.7),
      box(4.6, 9.9, 6.4, 11.5), box(7.4, 9.9, 9.2, 11.5), box(10.2, 9.9, 12.0, 11.5),
      box(13.0, 9.9, 14.8, 11.5), box(15.8, 9.9, 17.6, 11.5), box(18.6, 9.9, 20.4, 11.5),
      box(5.6, 12.6, 9.4, 14.2), box(10.4, 12.6, 14.2, 14.2), box(15.2, 12.6, 18.4, 14.2),
    ],
  },
  {
    id: 'HEADSET',
    polys: [
      [...circle(12, 13.2, 8.6, 24).filter((p) => p[1] <= 13.2), ...hole([...circle(12, 13.2, 6.9, 24).filter((p) => p[1] <= 13.2)])],
      ...outline(2.6, 11.6, 7.4, 20.2, 1.8, 1.7),
      ...outline(16.6, 11.6, 21.4, 20.2, 1.8, 1.7),
    ],
  },
  {
    id: 'GAMEPAD',
    polys: [
      ...outline(2.0, 6.6, 22.0, 15.4, 3.2, 1.7),
      ...outline(2.4, 11.2, 9.2, 20.4, 2.8, 1.6),
      ...outline(14.8, 11.2, 21.6, 20.4, 2.8, 1.6),
      box(5.0, 9.4, 8.2, 10.6), box(6.0, 8.4, 7.2, 11.6),
      circle(17.6, 10.0, 1.2, 10),
    ],
  },
  {
    id: 'RECEIVER',
    polys: [
      ...outline(8.2, 8.6, 15.8, 20.8, 1.6, 1.6),
      ...outline(10.4, 3.0, 13.6, 9.4, 1.0, 1.4),
      box(11.2, 20.8, 12.8, 22.6),
    ],
  },
];

/**
 * Rasterise polygons into a square coverage mask.
 *
 * samples is the supersampling factor per axis; coverage is the share of
 * samples inside the shape, lifted so a thin outline does not read as grey on
 * the dark taskbar (the same reason the brand masks are lifted).
 */
export function rasterize(polys, boxSize, samples = 10, lift = 0.55) {
  const mask = new Uint8Array(boxSize * boxSize);
  const scale = boxSize / 24;
  const total = samples * samples;
  for (let y = 0; y < boxSize; y += 1) {
    for (let x = 0; x < boxSize; x += 1) {
      let inside = 0;
      for (let sy = 0; sy < samples; sy += 1) {
        for (let sx = 0; sx < samples; sx += 1) {
          const px = (x + (sx + 0.5) / samples) / scale;
          const py = (y + (sy + 0.5) / samples) / scale;
          let winding = 0;
          for (const poly of polys) {
            for (let i = 0; i < poly.length; i += 1) {
              const p1 = poly[i];
              const p2 = poly[(i + 1) % poly.length];
              const x1 = p1[0], y1 = p1[1], x2 = p2[0], y2 = p2[1];
              if ((y1 <= py && y2 > py) || (y2 <= py && y1 > py)) {
                const t = (py - y1) / (y2 - y1);
                if (x1 + t * (x2 - x1) > px) winding += y2 > y1 ? 1 : -1;
              }
            }
          }
          if (winding !== 0) inside += 1;
        }
      }
      const coverage = inside / total;
      mask[y * boxSize + x] = coverage === 0 ? 0 : Math.round(255 * Math.pow(coverage, lift));
    }
  }
  return mask;
}
