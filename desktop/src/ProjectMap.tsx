import { X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { weave } from "./cluster";
import { GraphView } from "./GraphView";
import { tr, trx } from "./i18n";
import { type Graph, ipc } from "./ipc";
import { Parts } from "./Parts";
import { say, toggleMap, useStore } from "./store";

import "./styles/map.css";

/** The view chosen last, while the app is open. */
let chosen = true;

/** The project at a glance, as the parts of an app or as the web of its files. */
export default function ProjectMap({ epoch }: { epoch: number }) {
	const [graph, setGraph] = useState<Graph>();
	const [error, setError] = useState("");
	const [web, setWeb] = useState(chosen);
	const tree = useStore((s) => s.tree);
	const changes = useStore((s) => s.changes);
	const messages = useStore((s) => s.messages);
	const writing = useStore((s) => s.live?.path ?? null);

	// Read again when the disk changes, never more than a tenth of the time.
	const cost = useRef(0);
	useEffect(() => {
		let alive = true;
		const timer = setTimeout(
			() => {
				const began = performance.now();
				ipc.graph(epoch).then(
					(g) => {
						cost.current = performance.now() - began;
						if (!alive) return;
						setGraph(g);
						setError("");
					},
					(e) => alive && setError(String(e)),
				);
			},
			cost.current ? Math.max(1200, cost.current * 10) : 0,
		);
		return () => {
			alive = false;
			clearTimeout(timer);
		};
	}, [epoch, tree, changes]);

	const touched = useMemo(() => {
		const paths = new Map<string, boolean>();
		for (const m of messages ?? [])
			if (m.role === "tool" && m.path)
				paths.set(
					m.path,
					paths.get(m.path) || /^(write|edit|multiedit|patch)/i.test(m.body),
				);
		if (writing) paths.set(writing, true);
		return paths;
	}, [messages, writing]);
	const places = useRef(new Map<string, { x: number; y: number }>());
	const scene = useMemo(() => {
		if (!graph || !web) return null;
		return weave(graph, new Set(touched.keys()), places.current);
		// What is touched later only changes the light, not the place of the files.
	}, [graph, web]);
	useEffect(
		() => () => {
			for (const n of scene?.nodes ?? [])
				places.current.set(n.path, { x: n.x, y: n.y });
		},
		[scene],
	);
	useEffect(() => {
		if (error && graph) say(error);
	}, [error, graph]);
	const pick = (value: boolean) => {
		chosen = value;
		setWeb(value);
	};
	const empty = web ? scene?.nodes.length === 0 : graph?.files.length === 0;
	return (
		<section className="map" aria-label={tr("Mapa del proyecto")}>
			<div className="map-top">
				<strong>{tr("Mapa")}</strong>
				{graph && (
					<small>
						{graph.files.length}
						{graph.files.length === 1 ? tr(" archivo") : tr(" archivos")}
						{scene &&
							` · ${scene.links.length} ${scene.links.length === 1 ? tr("conexión") : tr("conexiones")}`}
						{scene && scene.left > 0 && trx` · ${scene.left} sin mostrar`}
						{graph.partial && " · lectura parcial"}
					</small>
				)}
				<fieldset className="segmented" aria-label={tr("Cómo verlo")}>
					<button type="button" aria-pressed={!web} onClick={() => pick(false)}>
						{tr("Simple")}
					</button>
					<button type="button" aria-pressed={web} onClick={() => pick(true)}>
						{tr("Grafo")}
					</button>
				</fieldset>
				<button
					type="button"
					className="icon"
					aria-label={tr("Cerrar el mapa")}
					title={tr("Cerrar")}
					onClick={toggleMap}
				>
					<X />
				</button>
			</div>
			{!graph && (
				<p className="map-wait" role={error ? "alert" : "status"}>
					{error || tr("Leyendo el proyecto…")}
				</p>
			)}
			{empty && (
				<p className="map-wait">
					{tr("Todavía no encontré archivos que se usen entre sí.")}
				</p>
			)}
			{!empty && !web && graph && (
				<Parts graph={graph} touched={touched} writing={writing} />
			)}
			{!empty && scene && (
				<GraphView scene={scene} touched={touched} writing={writing} />
			)}
		</section>
	);
}
