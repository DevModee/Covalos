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
import { tr } from "../i18n";
import type { Face } from "./store";

export const icons: Record<string, [typeof Folder, string]> = {
	folder: [Folder, tr("Carpeta")],
	code: [CodeXml, tr("Código")],
	terminal: [Terminal, "Terminal"],
	book: [BookOpen, tr("Libro")],
	palette: [Palette, tr("Diseño")],
	bot: [Bot, "Bot"],
	globe: [Globe, "Web"],
	star: [Star, tr("Estrella")],
	zap: [Zap, tr("Rayo")],
	gift: [Gift, tr("Regalo")],
	target: [Target, tr("Objetivo")],
	flow: [Workflow, tr("Flujo")],
	bug: [Bug, tr("Errores")],
	file: [FileText, tr("Documento")],
	mic: [Mic, "Audio"],
	layers: [Layers, tr("Capas")],
	puzzle: [Puzzle, tr("Módulo")],
	git: [FolderGit2, tr("Repositorio")],
	chat: [MessageSquare, tr("Conversación")],
	laptop: [Laptop, tr("Equipo")],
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
