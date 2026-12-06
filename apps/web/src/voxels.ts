// Placeholder pet models built from voxels in code, until the species packs
// export glTF from vox-art. Pure data, so it is tested without WebGL.
import type { Stage } from "./rules";

export interface Voxel {
  x: number;
  y: number;
  z: number;
  color: number;
}

export interface Palette {
  body: number;
  belly: number;
  accent: number;
  eye: number;
}

const PALETTES: Record<string, Palette> = {
  sprout: { body: 0x7cc46a, belly: 0xd8efb4, accent: 0x3f8f3a, eye: 0x1d2420 },
  ember: { body: 0xf08a4b, belly: 0xffd59e, accent: 0xd64532, eye: 0x24181a },
  ripple: { body: 0x5aa7e0, belly: 0xcfe8fb, accent: 0x2f6fb5, eye: 0x161d2a },
};
const FALLBACK: Palette = { body: 0xb9b4ad, belly: 0xe6e2dc, accent: 0x8a857e, eye: 0x202020 };

export function palette(species: string): Palette {
  return PALETTES[species] ?? FALLBACK;
}

/** Body half-sizes (x, y, z) in voxels per stage. */
const SIZE: Record<Stage, [number, number, number]> = {
  egg: [2.6, 3.4, 2.6],
  baby: [2.6, 2.4, 2.4],
  child: [3.2, 3.0, 2.8],
  teen: [3.6, 3.6, 3.1],
  adult: [4.0, 4.2, 3.4],
};

/** Builds a pet. Origin is the centre of the base; +y is up, +z faces the viewer. */
export function petVoxels(species: string, stage: Stage, eyesClosed = false): Voxel[] {
  const p = palette(species);
  const [rx, ry, rz] = SIZE[stage];
  const out: Voxel[] = [];
  const cy = ry;
  for (let x = -Math.ceil(rx); x <= Math.ceil(rx); x++) {
    for (let y = 0; y <= Math.ceil(2 * ry); y++) {
      for (let z = -Math.ceil(rz); z <= Math.ceil(rz); z++) {
        const d = (x / rx) ** 2 + ((y - cy) / ry) ** 2 + (z / rz) ** 2;
        if (d > 1) continue;
        let color = p.body;
        if (stage === "egg") {
          // Speckles in a fixed pattern.
          if ((x * 7 + y * 13 + z * 5) % 9 === 0) color = p.accent;
        } else if (z > rz * 0.55 && y < cy && Math.abs(x) < rx * 0.6) {
          color = p.belly;
        }
        out.push({ x, y, z, color });
      }
    }
  }
  if (stage === "egg") return out;

  // Eyes on the front surface.
  const eyeY = Math.round(cy + ry * 0.25);
  const eyeX = Math.max(1, Math.round(rx * 0.4));
  for (const ex of [-eyeX, eyeX]) {
    const front = frontZ(out, ex, eyeY);
    if (front === undefined) continue;
    const v = out.find((o) => o.x === ex && o.y === eyeY && o.z === front);
    if (v) v.color = eyesClosed ? p.accent : p.eye;
    if (!eyesClosed) {
      const below = out.find((o) => o.x === ex && o.y === eyeY - 1 && o.z === frontZ(out, ex, eyeY - 1));
      if (below && stage !== "baby") below.color = p.eye;
    }
  }

  // Feet.
  for (const fx of [-Math.round(rx * 0.5), Math.round(rx * 0.5)]) {
    out.push({ x: fx, y: -1, z: 1, color: p.accent });
  }

  // Grown pets show their species: a leaf, a flame tuft or a fin on top.
  if (stage === "teen" || stage === "adult") {
    const top = Math.ceil(2 * ry);
    const tall = stage === "adult" ? 3 : 2;
    for (let i = 1; i <= tall; i++) {
      out.push({ x: 0, y: top + i, z: 0, color: p.accent });
      if (species === "sprout" && i === tall) {
        out.push({ x: -1, y: top + i, z: 0, color: p.accent }, { x: 1, y: top + i + 1, z: 0, color: p.accent });
      }
      if (species === "ripple") out.push({ x: 0, y: top + i - 1, z: -1, color: p.accent });
    }
  }
  return out;
}

function frontZ(voxels: Voxel[], x: number, y: number): number | undefined {
  let best: number | undefined;
  for (const v of voxels) if (v.x === x && v.y === y && (best === undefined || v.z > best)) best = v.z;
  return best;
}
