import { buffers } from "../buffers";
import { get, navigate, selectWorkspace } from "../store";
import type { Cursor, Overlay, WorkspaceApi } from "./api";
import { projectSource, signals } from "./signals";

export function freeze(epoch: number, intention: string) {
	const { active, view } = get();
	if (view?.epoch !== epoch) throw new Error("stale");
	const state = active && buffers.state(active);
	let cursor: Cursor | null = null;
	if (active && state) {
		const head = state.selection.main.head;
		const line = state.doc.lineAt(head);
		cursor = { path: active, line: line.number, column: head - line.from + 1 };
	}
	return signals.freeze(epoch, intention, cursor);
}

export function overlays(changed: string[]): Overlay[] {
	const { tabs, live } = get();
	return tabs
		.filter(
			(t) =>
				projectSource(t.path) &&
				!t.gone &&
				!t.conflict &&
				!t.readOnly &&
				live?.path !== t.path &&
				(t.dirty || changed.includes(t.path)) &&
				buffers.state(t.path),
		)
		.map((t) => ({
			path: t.path,
			text: buffers.dirty(t.path) ? buffers.text(t.path) : null,
		}));
}

/** Keep the existing project switch and unsaved-buffer protections. */
export async function enterTask(
	api: WorkspaceApi,
	task: string,
	cursor: Cursor | null,
) {
	const workspaceId = await api.register(task);
	if (!api.current()) return;
	await selectWorkspace(workspaceId);
	if (get().view?.workspace.id === workspaceId && cursor)
		await navigate({ ...cursor, length: 0 });
}
