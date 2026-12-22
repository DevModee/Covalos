// Rasterize the original pixel mark. Run with Node and sharp available.
// The optional --suite flag updates the two sibling clients as well.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const suite = process.argv.includes("--suite");
const sharp = createRequire(suite ? root + "../Covalos-web/package.json" : import.meta.url)("sharp");
const brand = root + "assets/brand/";
const mark = readFileSync(brand + "covalos-mark.svg", "utf8");
const mono = (color) => mark.replace(/#[0-9a-f]{6}/gi, color);
const tile = (radius, scale = 0.78, background = "#101310", art = mark) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
    <rect width="256" height="256" rx="${radius}" fill="${background}"/>
    <g transform="translate(128 128) scale(${scale}) translate(-128 -128)">${art.replace(/<svg[^>]*>|<\/svg>/g, "")}</g>
  </svg>`;
const raster = (svg, size) => sharp(Buffer.from(svg)).resize(size, size).ensureAlpha().png();
const save = (file, svg, size) => raster(svg, size).toFile(file);
const app = tile(56);
writeFileSync(brand + "covalos-mark-mono-light.svg", mono("#FFFFFF"));
writeFileSync(brand + "covalos-mark-mono-dark.svg", mono("#101310"));
await save(brand + "covalos-mark-256.png", mark, 256);
await save(brand + "covalos-mark-mono-64.png", mono("#FFFFFF"), 64);
await save(brand + "covalos-app-256.png", app, 256);

// ICO directory with one embedded RGBA PNG per size.
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const header = Buffer.alloc(6 + 16 * sizes.length);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
const layers = [header];
let offset = header.length;
for (const [i, size] of sizes.entries()) {
  const data = await raster(app, size).toBuffer();
  const pos = 6 + 16 * i;
  header[pos] = header[pos + 1] = size % 256;
  header.writeUInt16LE(1, pos + 4);
  header.writeUInt16LE(32, pos + 6);
  header.writeUInt32LE(data.length, pos + 8);
  header.writeUInt32LE(offset, pos + 12);
  layers.push(data);
  offset += data.length;
}
const ico = Buffer.concat(layers);
writeFileSync(brand + "covalos-icon.ico", ico);
if (suite) {
  const web = root + "../Covalos-web/";
  const assets = root + "../CovalosApp/assets/";
  writeFileSync(web + "app/favicon.ico", ico);
  await save(web + "app/icon.png", app, 256);
  await save(web + "app/apple-icon.png", tile(0), 180);
  await save(web + "public/images/covalos-app-256.png", app, 256);
  await save(assets + "icon.png", tile(0), 1024);
  await save(assets + "favicon.png", app, 64);
  await save(assets + "android-icon-background.png", tile(0, 0, "#101310", ""), 1024);
  await save(assets + "android-icon-foreground.png", tile(0, 0.62, "none"), 1024);
  await save(assets + "android-icon-monochrome.png", tile(0, 0.62, "none", mono("#FFFFFF")), 1024);
  await save(assets + "splash-icon.png", tile(0, 0.65, "none"), 1024);
  await save(assets + "mark.png", mono("#FFFFFF"), 128);
}
