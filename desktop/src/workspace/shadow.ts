import type { Overlay, Report } from "./api";

type Callbacks = {
	buffer: (paths: string[]) => Overlay[];
	check: (buffers: Overlay[]) => Promise<Report>;
	publish: (report: Report) => void;
	error: (reason: unknown) => void;
};

/** One in flight, one coalesced successor. A late report never overwrites
 * a newer edit. Buffer materialization is deferred until the debounce ends. */
export function shadowQueue(callbacks: Callbacks, delay = 750) {
	let timer: ReturnType<typeof setTimeout> | undefined;
	let version = 0;
	let running = false;
	let stopped = false;
	let ready = false;
	const changed = new Set<string>();
	async function flush() {
		if (!ready || stopped || running) return;
		ready = false;
		running = true;
		const mine = version;
		const batch = [...changed];
		try {
			const buffers = callbacks.buffer(batch);
			if (buffers.length) {
				const report = await callbacks.check(buffers);
				if (mine === version) callbacks.publish(report);
			}
		} catch (e) {
			if (mine === version) callbacks.error(e);
		} finally {
			running = false;
			if (mine === version) changed.clear();
			if (ready) void flush();
		}
	}
	return {
		changed(path: string) {
			if (stopped) return;
			changed.add(path);
			version++;
			ready = false;
			clearTimeout(timer);
			timer = setTimeout(() => {
				ready = true;
				void flush();
			}, delay);
		},
		stop() {
			stopped = true;
			version++;
			clearTimeout(timer);
			changed.clear();
		},
	};
}
