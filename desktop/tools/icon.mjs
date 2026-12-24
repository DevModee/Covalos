// Compile the app mark into the Windows multi-resolution icon.
import { readFile, writeFile } from "node:fs/promises";
import {chromium} from "playwright-core";
const svg=await readFile("public/mark.svg","utf8");
const sizes=[16,20,24,32,40,48,64,128,256];
const header=Buffer.alloc(6+16*sizes.length);
header.writeUInt16LE(1,2);
header.writeUInt16LE(sizes.length,4);
const parts=[header];
const browser=await chromium.launch({channel:"chrome", headless:true});
try {
const page=await browser.newPage();
let pos=header.length;
for (const [i,n] of sizes.entries()) {
await page.setViewportSize({width:n,height:n});
await page.setContent(`<style>body{margin:0;background:transparent}div{width:100%;height:100%;display:grid;place-items:center;background:#101310;border-radius:22%}svg{width:78.125%}</style><div>${svg}</div>`);
const data=await page.screenshot({omitBackground:true});
const offset=6+i*16;
header[offset]=header[offset+1]=n%256;
header.writeUInt16LE(1,offset+4);header.writeUInt16LE(32,offset+6);
header.writeUInt32LE(data.length,offset+8);header.writeUInt32LE(pos,offset+12);
parts.push(data);pos+=data.length;
}
await writeFile("src-tauri/icons/icon.ico",Buffer.concat(parts));
await writeFile(".qa/icon-a.png",parts.at(-1));
} finally{await browser.close()}
