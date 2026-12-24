import {
	ChevronDown,
	ChevronUp,
	Music2,
	Pause,
	Play,
	SkipBack,
	SkipForward,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { tr } from "../i18n";
import { ipc, type Track, type Transport } from "../ipc";
import { comboOf, readable } from "../keys";
import { get, say, useStore } from "../store";
import { active, mediaId } from "./catalog";
import "./spotify.css";

const key = (song: Track) => `${song.title}\n${song.artist}`;
const commands = {
	musicBack: "previous",
	musicToggle: "toggle",
	musicNext: "next",
} as const;
export function transport(action: keyof typeof commands) {
	if (!active(get().extensions, mediaId)) return false;
	void ipc
		.spotify(commands[action])
		.then((result) => {
			if (!result)
				say(tr("Abrí Spotify para Windows para usar los controles."));
			window.dispatchEvent(new Event("spotify-refresh"));
		})
		.catch(say);
	return true;
}
export function Spotify() {
	const enabled = useStore((s) => active(s.extensions, mediaId));
	return enabled ? <Player /> : null;
}
function Player() {
	const [track, setTrack] = useState<Track | null>(null);
	const [message, show] = useState(tr("Buscando Spotify…"));
	const [folded, fold] = useState(false);
	const [busy, wait] = useState(false);
	const latest = useRef<Track | null>(null);
	const sequence = useRef(0);
	const pending = useRef(false);
	useStore((s) => s.prefs.keys);
	async function refresh(action: Transport = "status") {
		if (pending.current || document.hidden) return;
		const id = ++sequence.current;
		const last = latest.current;
		if (action !== "status") {
			pending.current = true;
			wait(true);
		}
		try {
			const song = await ipc.spotify(action, last ? key(last) : "");
			if (id !== sequence.current) return;
			if (song && last && key(song) === key(last)) song.cover ??= last.cover;
			latest.current = song;
			setTrack(song);
			show(song ? "" : tr("Abrí Spotify para Windows"));
		} catch (e) {
			if (id !== sequence.current) return;
			show(String(e));
			latest.current = null;
			setTrack(null);
		} finally {
			if (id === sequence.current) {
				pending.current = false;
				wait(false);
			}
		}
	}
	const update = useRef(refresh);
	useEffect(() => {
		const poll = () => void update.current();
		poll();
		const timer = setInterval(poll, folded ? 10000 : 3000);
		document.addEventListener("visibilitychange", poll);
		window.addEventListener("spotify-refresh", poll);
		return () => {
			clearInterval(timer);
			++sequence.current;
			pending.current = false;
			document.removeEventListener("visibilitychange", poll);
			window.removeEventListener("spotify-refresh", poll);
		};
	}, [folded]);
	const buttons = [
		["musicBack", tr("Anterior"), SkipBack],
		[
			"musicToggle",
			track?.playing ? tr("Pausar") : tr("Reanudar"),
			track?.playing ? Pause : Play,
		],
		["musicNext", tr("Siguiente"), SkipForward],
	] as const;
	return (
		<section className="spotify" aria-label="Spotify">
			<button
				type="button"
				className="spotify-info"
				aria-expanded={!folded}
				disabled={busy}
				onClick={() => fold(!folded)}
				title={track ? `${track.title} · ${track.artist}` : message}
			>
				{track?.cover ? <img src={track.cover} alt="" /> : <Music2 />}
				<span>
					<strong className="clip">{track?.title || "Spotify"}</strong>
					{!folded && (
						<small className="clip">{message || track?.artist}</small>
					)}
				</span>
				{folded ? <ChevronUp /> : <ChevronDown />}
			</button>
			{!folded && track && (
				<>
					{track.duration > 0 && (
						<progress
							aria-label={tr("Progreso de la canción")}
							value={Math.max(0, Math.min(track.position, track.duration))}
							max={track.duration}
						/>
					)}
					<div>
						{buttons.map(([command, label, Icon]) => (
							<button
								className="icon"
								key={command}
								type="button"
								title={`${label} (${readable(comboOf(command))})`}
								aria-label={label}
								disabled={busy || !track[commands[command]]}
								onClick={() => void refresh(commands[command])}
							>
								<Icon />
							</button>
						))}
					</div>
				</>
			)}
		</section>
	);
}
