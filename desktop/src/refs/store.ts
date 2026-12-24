// What the person chose about projects, marked messages and dismissed versions.
// It lives in this computer's storage, apart from the settings.
import { useSyncExternalStore } from "react";

function saved<T>(key: string, empty: T, valid: (v: unknown) => boolean) {
	let value = empty;
	try {
		const read: unknown = JSON.parse(localStorage.getItem(key) ?? "null");
		if (read && valid(read)) value = read as T;
	} catch {}
	const listeners = new Set<() => void>();
	const subscribe = (on: () => void) => {
		listeners.add(on);
		return () => listeners.delete(on);
	};
	return {
		use: () => useSyncExternalStore(subscribe, () => value),
		get: () => value,
		set(next: T) {
			value = next;
			// A full storage keeps the choice for this session.
			try {
				localStorage.setItem(key, JSON.stringify(next));
			} catch {}
			for (const on of listeners) on();
		},
	};
}

export type Face = {
	kind: "icon" | "emoji" | "image";
	value: string;
	color: string;
};
export type ProjectLook = { name?: string; face?: Face };

const object = (v: unknown) => typeof v === "object" && !Array.isArray(v);

/** By workspace id. */
export const looks = saved<Record<string, ProjectLook>>(
	"covalos.projects.1",
	{},
	object,
);
/** Message numbers marked in each conversation. */
export const bookmarks = saved<Record<string, number[]>>(
	"covalos.marks.1",
	{},
	object,
);
/** The newest version of each CLI that was dismissed. */
export const dismissed = saved<Record<string, string>>(
	"covalos.updates.1",
	{},
	object,
);

export function toggleBookmark(thread: string, seq: number) {
	const all = bookmarks.get();
	const list = all[thread] ?? [];
	bookmarks.set({
		...all,
		[thread]: list.includes(seq)
			? list.filter((n) => n !== seq)
			: [...list, seq],
	});
}

let creating = false;
const watching = new Set<() => void>();
export function showNewProject(open = true) {
	creating = open;
	for (const on of watching) on();
}
export const useNewProject = () =>
	useSyncExternalStore(
		(on) => {
			watching.add(on);
			return () => watching.delete(on);
		},
		() => creating,
	);
