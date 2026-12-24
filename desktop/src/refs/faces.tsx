import {
	BookOpen,
	Bot,
	Bug,
	CodeXml,
	FileText,
	Folder,
	FolderGit2,
	Gift,
	Globe,
	Laptop,
	Layers,
	MessageSquare,
	Mic,
	Palette,
	Puzzle,
	Star,
	Target,
	Terminal,
	Workflow,
	Zap,
} from "lucide-react";
import type { Face } from "./store";

export const icons: Record<string, [typeof Folder, string]> = {
	folder: [Folder, "Carpeta"],
	code: [CodeXml, "Código"],
	terminal: [Terminal, "Terminal"],
	book: [BookOpen, "Libro"],
	palette: [Palette, "Diseño"],
	bot: [Bot, "Bot"],
	globe: [Globe, "Web"],
	star: [Star, "Estrella"],
	zap: [Zap, "Rayo"],
	gift: [Gift, "Regalo"],
	target: [Target, "Objetivo"],
	flow: [Workflow, "Flujo"],
	bug: [Bug, "Errores"],
	file: [FileText, "Documento"],
	mic: [Mic, "Audio"],
	layers: [Layers, "Capas"],
	puzzle: [Puzzle, "Módulo"],
	git: [FolderGit2, "Repositorio"],
	chat: [MessageSquare, "Conversación"],
	laptop: [Laptop, "Equipo"],
};

export const emojis = [
	"🚀",
	"✨",
	"🔥",
	"🌙",
	"🌿",
	"🍀",
	"🌊",
	"⚡",
	"🎯",
	"🎨",
	"🎮",
	"🎵",
	"📦",
	"📚",
	"📝",
	"🧪",
	"🔧",
	"🔒",
	"🤖",
	"🦀",
	"🐍",
	"🐳",
	"🦊",
	"🏠",
];

export const colors = [
	"#dddddd",
	"#ff6369",
	"#ff9850",
	"#ffd84a",
	"#3fc47a",
	"#3b9cff",
	"#b083f7",
	"#f08ac8",
];

const HEX = /^#[0-9a-f]{6}$/i;

export function FaceMark({ face }: { face: Face }) {
	if (face.kind === "image" && face.value.startsWith("data:image/"))
		return <img className="face" alt="" src={face.value} />;
	if (face.kind === "emoji")
		return (
			<i className="face" aria-hidden="true">
				{face.value.slice(0, 4)}
			</i>
		);
	const [Icon] = icons[face.value] ?? icons.folder;
	return (
		<i
			className="face"
			aria-hidden="true"
			style={{ color: HEX.test(face.color) ? face.color : undefined }}
		>
			<Icon />
		</i>
	);
}
