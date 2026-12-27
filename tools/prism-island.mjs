// Render the Player Land icon with Node >= 22. No GPU, fonts or npm packages.
// Run: node tools/prism-island.mjs
import { writeFileSync } from 'node:fs';
import { crc32, deflateSync } from 'node:zlib';

const out = new URL('../assets/', import.meta.url);

const save = (name, data) => writeFileSync(new URL(name, out), data);
const aspect = 1.58;
const halfStraight = (aspect - 1) / 2;
const sat = x => Math.max(0, Math.min(1, x));
const mix = (a, b, t) => a + (b - a) * t;
const bell = x => Math.exp(-x * x);
function smooth(a, b, x) {
  const t = sat((x - a) / (b - a));
  return t * t * (3 - 2 * t);
}

// Position along the lower arc, from the left shoulder to the right.
// Keep the warm and cool ends of the spectrum visible as they climb the sides.
const spectrum = [
  [-0.08, 0x8029ff], [0.044, 0xfa109b], [0.10, 0xff0c63],
  [0.20, 0xff221c], [0.262, 0xff5705], [0.363, 0xffc400],
  [0.405, 0xffee1c], [0.472, 0x31ff59], [0.51, 0x04ffb2],
  [0.58, 0x00cbff], [0.676, 0x1050ff], [0.768, 0x441aff],
  [0.896, 0xad29ff], [1.05, 0xff38d0],
].map(([t, rgb]) => [t, [rgb >> 16, (rgb >> 8) & 255, rgb & 255]]);

function prism(t) {
  let i = 1;
  while (i < spectrum.length - 1 && t > spectrum[i][0]) i++;
  const [u, a] = spectrum[i - 1], [v, b] = spectrum[i];
  const f = sat((t - u) / (v - u));
  return a.map((ch, k) => mix(ch, b[k], mix(f, smooth(0, 1, f), 0.36)) / 255);
}

// Rounded triangle from BRAND_PLAY (IslandPreview/src/ui/home.rs). Its three corner
// circles have radius 9 and centres (41, 23), (77.3, 44), (41, 65) before translation.
function playDistance(x, y, size) {
  x = x / size + 12.5;
  y = Math.abs(y / size);
  const t = sat((x * 36.3 + (21 - y) * 21) / (36.3 ** 2 + 21 ** 2));
  const slant = Math.hypot(x - 36.3 * t, y - 21 * (1 - t));
  const back = Math.hypot(x, Math.max(0, y - 21));
  const inside = x >= 0 && x * 21 + y * 36.3 <= 21 * 36.3;
  return ((inside ? -1 : 1) * Math.min(slant, back) - 9) * size;
}

// CPU adaptation of glisse_glass.wgsl, AudioDock (variant 3). Coordinates in
// island heights. Export straight alpha so the real desktop supplies the backdrop.
function island(x, y, small) {
  // sd_superellipse_box and rbox_smooth_normal for a true capsule (squircle_k = 0).
  const dx = x - Math.max(-halfStraight, Math.min(halfStraight, x));
  const radius = Math.sqrt(dx * dx + y * y);
  const d = 0.5 - radius;
  if (d < 0) return [0, 0, 0, 0];
  const nx = dx / (radius || 1), ny = y / (radius || 1);
  const v = y + 0.5;
  const topVoid = (1 - smooth(0.340, 0.804, v - 0.018 * bell(x / 0.4))) ** 1.70;
  const floor = 0.077 + 0.104 * smooth(0, 0.30, d) + 0.16 * small;
  const tint = mix(floor, 0.997, topVoid);
  const glass = [0.018, 0.020, 0.028].map((c, k) => mix(c, [0.002, 0.003, 0.005][k], topVoid));
  const dome = bell((x + 0.43) / 0.54) * bell((v - 0.065 + x * 0.12) / 0.147);
  const sheen = 0.012 + 0.102 * dome + 0.025 * bell((v - 0.67) / 0.22);

  // Freeze the musical pulse. Replace the two album colours with a continuous
  // spectrum following the tangent, so hues also travel around each end cap.
  const s = x - dx + 0.5 * Math.atan2(dx, Math.max(0.08, y));
  const u = 0.5 + s / (2 * halfStraight + Math.PI * 0.5);
  const t = mix(0.5 + x / aspect, u, smooth(0.28, 0.04, d));
  const color = prism(t + 0.085 * d * Math.sin(19 * t));
  const side = Math.abs(nx) ** 1.45 * smooth(0.22, 0.82, v);
  const focus = 1 + 0.19 * (2 * nx * ny) ** 2;
  const envelope = sat(smooth(0.34, 0.86, v) + 0.78 * side) * focus;
  const wave = 0.99 + 0.09 * Math.sin(t * 15 - 1) + 0.06 * Math.cos(t * 30 - 1);
  const depth = d / (1 + 0.45 * small);
  const filament = Math.exp(-depth / 0.014);
  const fiber = Math.exp(-depth / 0.049);
  const caustic = Math.exp(-depth / 0.13);
  const band = bell((depth - 0.042 * wave) / (0.046 * wave));
  const light = envelope * wave;
  const stain = sat(light * (0.55 * fiber + 0.48 * caustic + 0.32 * band));
  const bloom = light * (0.21 * fiber + 0.38 * caustic + 0.18 * band);

  // Grazing light over the black dome, with a weaker return on the opposite rim.
  const facing = nx + ny;
  const direction = (facing > 0 ? 0.52 : 1) * sat(Math.abs(facing)) ** 1.42;
  const rim = (0.07 + 0.54 * direction * focus) * (1 - 0.50 * small);
  const glint = bell((x + 0.54) / 0.205) * bell((v - 0.11) / 0.164);
  const reflection = glint * (0.31 * bell((depth - 0.017) / 0.012) + 0.15 * bell(depth / 0.060))
    + 0.19 * bell((v + x * 0.32 - 0.376) / 0.075) * bell((depth - 0.010) / 0.017)
    + 0.10 * bell((v - 0.127) / 0.26) * bell((x - 0.60) / 0.12) * bell(depth / 0.065);
  const specular = rim * (bell((depth - 0.006) / 0.0045) + 0.24 * Math.exp(-depth / 0.021)) + reflection;
  const lens = 0.015 + 0.012 * wave * wave + 0.008 * nx * nx;
  const flare = 0.5 + 0.5 * Math.sin(18 * t + 0.57);
  const core = light * (0.13 * filament + (0.25 + 0.48 * flare) * bell((depth - lens) / 0.010));
  const alpha = mix(tint, 1, sat(stain + 0.38 * bloom + specular));
  const rgb = glass.map((g, k) => {
    const base = mix(g + sheen, color[k], stain) * (1 - 0.66 * filament);
    const lit = sat(base + bloom * color[k] * (1 - 0.56 * base));
    return mix(lit, 1, sat(specular + core));
  });
  return [...rgb, alpha];
}

// The same five-tap footprint as glisse_glass.wgsl. Keep all samples
// premultiplied until the bevel reflections and the frost have been combined.
function frostedSample(x, y, nx, ny, pull, spread, small) {
  const cx = x - nx * pull, cy = y - ny * pull;
  const center = island(cx, cy, small);
  if (pull > 0.005) {
    const dx = nx * pull * 0.042, dy = ny * pull * 0.042;
    center[0] = mix(center[0], island(cx + dx, cy + dy, small)[0], 0.84);
    center[2] = mix(center[2], island(cx - dx, cy - dy, small)[2], 0.84);
  }
  const sum = center.map((c, k) => 2 * (k === 3 ? c : c * center[3]));
  for (const dx of [-spread, spread]) {
    for (const dy of [-spread, spread]) {
      const p = island(cx + dx, cy + dy, small);
      for (let k = 0; k < 3; k++) sum[k] += p[k] * p[3];
      sum[3] += p[3];
    }
  }
  return sum.map(c => c / 6);
}

// One continuous surface. Only samples inside the original triangle change.
function shade(x, y, small, pixel) {
  const scale = 0.0073 + 0.00165 * small;
  const cy = y + 0.014;
  const depth = -playDistance(x, cy, scale);
  if (depth <= 0) return island(x, y, small);

  const bevel = Math.max(0.059, Math.min(0.133, 2.1 * pixel));
  const epsilon = 0.002;
  const normal = (dx, dy) => (playDistance(x + dx, cy + dy, scale)
    - playDistance(x - dx, cy - dy, scale)) / (2 * epsilon);
  const nx = normal(epsilon, 0), ny = normal(0, epsilon);

  // Same circular/quartic Snell profile and RGB dispersion as glisse_glass.wgsl.
  const t = sat(depth / bevel);
  const pull = 0.465 * mix(1 - Math.sqrt((2 - t) * t), (1 - t) ** 2.55, 0.40);
  const thickness = smooth(0.04, 0.55, t);
  const sample = frostedSample(x, y, nx, ny, pull, 0.066 * thickness, small);

  // White scatter follows the upper-left light on the dome. The thin bevel
  // transmits more light from the spectrum at the bottom of the island.
  const lighting = 1 - smooth(-0.139, 0.195, cy + 0.35 * x + 0.9 * x * x);
  // Microscopic variation in the scatter stays fixed to each export pixel.
  const u = Math.floor(x / pixel), v = Math.floor(y / pixel);
  let seed = Math.imul(u, 0x1f1f1f1f) ^ Math.imul(v, 0x6be22e69);
  seed = Math.imul(seed ^ (seed >>> 16), 0x45d9f3b);
  const grain = ((seed >>> 0) / 4294967296 - 0.5) * 0.021 * (1 - small) * thickness;
  const frost = mix(0.515 + 0.445 * lighting + grain, 0.84, small) * (0.70 + 0.30 * thickness);
  const bounce = prism(0.545 + x * 0.88);
  const spill = 0.014 + 0.081 * (1 - lighting);

  // Grazing specular and the return from the spectral lip.
  const key = sat(-0.68 * nx - 0.74 * ny);
  const fill = sat(0.46 * nx + 0.89 * ny);
  const fresnel = (1 - t) ** 5;
  const rim = (0.24 + 0.96 * key + 0.45 * fill ** 2) * bell((t - 0.083) / (0.085 + small * 0.22));
  const glint = key * key * 0.62 * bell((t - 0.14) / 0.19);
  const lens = 0.31 + 0.145 * bell((x - 0.06) / 0.14);
  const color = prism(0.486 + x * 1.08 + nx * 0.131);
  const fade = 1 - smooth(0.80, 1, t);
  const flare = (0.06 + 0.48 * fill) * bell((t - lens) / 0.224) * fade;
  const streak = 0.22 * fill * bell((t - lens + 0.015) / 0.076);
  const tip = 0.40 * bell(cy / 0.029) * bell((t - 0.164) / 0.21) * sat(nx);
  // Widen subpixel highlights at taskbar sizes.
  const pixelRim = (1 - smooth(0.68, 1.46, depth / pixel)) * smooth(0.005, 0.028, pixel);
  const spec = sat(rim + 0.22 * fresnel + glint + streak + tip + 0.61 * pixelRim) * fade;
  const transmission = (1 - frost) * (1 - flare) * (1 - spec);
  const alpha = 1 - (1 - sample[3]) * transmission;
  const rgb = color.map((hue, k) => {
    const white = mix(1, bounce[k], spill);
    const transmitted = mix(sample[k], white, frost);
    const reflected = mix(transmitted, 0.55 + 0.45 * hue, flare);
    return mix(reflected, 1, spec) / alpha;
  });
  return [...rgb, alpha];
}

function render(size) {
  const pixels = Buffer.alloc(size * size * 4);
  const samples = size <= 64 ? 12 : size <= 256 ? 5 : 3;
  const small = 1 - smooth(18, 64, size);
  const height = size * mix(0.946, 0.992, small) / aspect;
  for (let row = 0; row < size; row++) {
    if (Math.abs(row + 0.5 - size / 2) > height / 2 + 0.5) continue;
    for (let col = 0; col < size; col++) {
      // Integrate coverage in premultiplied space, avoiding dark outlines at small sizes.
      let r = 0, g = 0, b = 0, a = 0;
      for (let j = 0; j < samples; j++) {
        for (let i = 0; i < samples; i++) {
          const x = (col + (i + 0.5) / samples - size / 2) / height;
          const y = (row + (j + 0.5) / samples - size / 2) / height;
          const p = shade(x, y, small, 1 / height);
          r += p[0] * p[3];
          g += p[1] * p[3];
          b += p[2] * p[3];
          a += p[3];
        }
      }
      if (a === 0) continue;
      const at = 4 * (row * size + col);
      pixels[at] = Math.round(r * 255 / a);
      pixels[at + 1] = Math.round(g * 255 / a);
      pixels[at + 2] = Math.round(b * 255 / a);
      pixels[at + 3] = Math.round(a * 255 / (samples * samples));
    }
  }
  return pixels;
}

function chunk(type, data) {
  const bytes = Buffer.alloc(12 + data.length);
  bytes.writeUInt32BE(data.length);
  bytes.write(type, 4);
  data.copy(bytes, 8);
  bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), bytes.length - 4);
  return bytes;
}

function png(w, h, pixels) {
  const header = Buffer.alloc(13);
  header[8] = 8; // 8 bits per channel
  header[9] = 6; // RGBA
  header.writeUInt32BE(w);
  header.writeUInt32BE(h, 4);
  const stride = w * 4;
  const rows = Buffer.alloc(h * (stride + 1));
  for (let y = 0; y < h; y++) {
    const p = y * (stride + 1);
    rows[p] = 1; // PNG Sub
    for (let x = 0; x < stride; x++) {
      const i = y * stride + x;
      rows[p + 1 + x] = pixels[i] - (x < 4 ? 0 : pixels[i - 4]);
    }
  }
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', header),
    chunk('sRGB', Buffer.of(0)),
    chunk('IDAT', deflateSync(rows, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// Same size set as IslandPreview/examples/icon.rs. Encode each optical size as
// an individual lossless 32-bit PNG frame in the Windows icon directory.
function ico(sizes) {
  const directory = Buffer.alloc(6 + sizes.length * 16);
  directory.writeUInt16LE(1, 2);
  directory.writeUInt16LE(sizes.length, 4);
  let offset = directory.length;
  const frames = sizes.map((size, i) => {
    const frame = png(size, size, render(size));
    const at = 6 + i * 16;
    directory[at] = directory[at + 1] = size & 255;
    directory.writeUInt16LE(1, at + 4);
    directory.writeUInt16LE(32, at + 6);
    directory.writeUInt32LE(frame.length, at + 8);
    directory.writeUInt32LE(offset, at + 12);
    offset += frame.length;
    return frame;
  });
  return Buffer.concat([directory, ...frames]);
}

save('player-land.png', png(1024, 1024, render(1024)));
save('ktp.ico', ico([16, 20, 24, 32, 40, 48, 64, 96, 128, 256]));

// Trim the square icon's transparent margins for inline use in Rune and the README.
const inline = render(256);
const rows = [];
for (let y = 51; y < 205; y++) {
  const left = (y * 256 + 7) * 4;
  rows.push(inline.subarray(left, left + 242 * 4));
}
const logo = Buffer.concat(rows);
save('player-land.rgba', logo);
const inlinePng = png(242, 154, logo).toString('base64');
save('player-land.svg', `<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128">
  <title>Player Land</title>
  <image width="128" height="128" href="data:image/png;base64,${inlinePng}"/>
</svg>\n`);
