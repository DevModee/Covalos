import { trx } from "./i18n";
import { languageOf } from "./language";

export type Attachment = { id: number; name: string } & (
	| { kind: "image"; media: string; data: string }
	| { kind: "text"; text: string; lang: string }
);
export const IMAGES = 5;
/** The provider reduces larger pictures anyway, so they leave from here already small. */
const SIDE = 1568;
const TEXT = 60_000;
let last = 0;

const read = (blob: Blob) =>
	new Promise<string>((done, fail) => {
		const reader = new FileReader();
		reader.onload = () => done(String(reader.result));
		reader.onerror = () => fail(reader.error);
		reader.readAsDataURL(blob);
	});
async function picture(file: File) {
	const image = await createImageBitmap(file);
	const scale = Math.min(1, SIDE / Math.max(image.width, image.height));
	let blob: Blob = file;
	if (scale < 1 || file.size > 2_000_000) {
		const canvas = new OffscreenCanvas(
			Math.max(1, Math.round(image.width * scale)),
			Math.max(1, Math.round(image.height * scale)),
		);
		canvas
			.getContext("2d")
			?.drawImage(image, 0, 0, canvas.width, canvas.height);
		// A screen keeps its sharp letters. A photo of that size would weigh too much.
		blob = await canvas.convertToBlob({ type: "image/png" });
		if (blob.size > 2_000_000)
			blob = await canvas.convertToBlob({ type: "image/jpeg", quality: 0.88 });
	}
	image.close();
	const url = await read(blob);
	return { media: blob.type, data: url.slice(url.indexOf(",") + 1) };
}

/** Reads what was chosen, pasted or dropped. What cannot travel is explained, one reason at a time. */
export async function attach(files: File[], held: Attachment[]) {
	const added: Attachment[] = [];
	let problem = "";
	let pictures = held.filter((a) => a.kind === "image").length;
	let room =
		TEXT -
		held.reduce((n, a) => n + (a.kind === "text" ? a.text.length : 0), 0);
	for (const file of files) {
		const name = file.name.replace(/[\n,]/g, " ") || "imagen.png";
		const id = ++last;
		try {
			if (/^image\/(png|jpeg|webp|gif)$/.test(file.type)) {
				if (pictures >= IMAGES) {
					problem = trx`Se pueden adjuntar hasta ${IMAGES} imágenes.`;
					continue;
				}
				added.push({ id, name, kind: "image", ...(await picture(file)) });
				pictures++;
				continue;
			}
			if (file.size > TEXT * 4) {
				problem = trx`${name} es muy grande para el mensaje. Si está en el proyecto, nombralo con @.`;
				continue;
			}
			const text = new TextDecoder("utf-8", { fatal: true })
				.decode(await file.arrayBuffer())
				.replace(/\r\n/g, "\n");
			if (text.includes("\0")) throw new Error("binary");
			if (text.length > room) {
				problem = trx`${name} es muy grande para el mensaje. Si está en el proyecto, nombralo con @.`;
				continue;
			}
			room -= text.length;
			added.push({
				id,
				name,
				kind: "text",
				text,
				lang: languageOf(name).toLowerCase().replace(/\s+/g, ""),
			});
		} catch {
			problem = trx`No se pudo leer ${name}. Se adjuntan imágenes y archivos de texto.`;
		}
	}
	return { added, problem };
}
