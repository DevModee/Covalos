// Validate an extension before sharing it. Uses the same parser as the app and never installs it.
import { open, readFile } from "node:fs/promises";
import { basename } from "node:path";
import {
	incompatible,
	inspect,
	limit,
	permission,
} from "../src/marketplace/catalog.ts";

async function check(path, expected) {
	const handle = await open(path, "r");
	try {
		const info = await handle.stat();
		if (!info.isFile() || info.size > limit)
			throw new Error("Elegí un archivo local de hasta 16 KB.");
		const data = Buffer.alloc(limit + 1);
		let length = 0;
		while (length < data.length) {
			const { bytesRead } = await handle.read(
				data,
				length,
				data.length - length,
				length,
			);
			if (!bytesRead) break;
			length += bytesRead;
		}
		const { item, hash } = await inspect(
			new File([data.subarray(0, length)], basename(path)),
		);
		if (expected && hash !== expected.toLowerCase())
			throw new Error("La huella SHA-256 no coincide.");
		const { version } = JSON.parse(
			await readFile(new URL("../package.json", import.meta.url), "utf8"),
		);
		const why = incompatible(item, version, process.platform === "win32");
		if (why) throw new Error(why);
		console.log(
			`${item.id} · ${item.version} · ${item.kind} · ${permission(item)}`,
		);
		console.log(`SHA-256 ${hash}`);
		console.log("Autor declarado sin verificar. El archivo no se instaló.");
	} finally {
		await handle.close();
	}
}

const [path, expected, ...extra] = process.argv.slice(2);
try {
	if (
		!path ||
		extra.length ||
		(expected !== undefined && !/^[0-9a-f]{64}$/i.test(expected))
	)
		throw new Error(
			"Uso recomendado — node tools/check-extension.mjs archivo.covalos.json [SHA-256]",
		);
	await check(path, expected);
} catch (error) {
	console.error(error.message);
	process.exitCode = 1;
}
