import { ipc } from "./ipc";
import { current } from "./prefs";

let audio: AudioContext | undefined;
/** Two soft notes. There is no sound file to load. */
export function chime() {
	audio ??= new AudioContext();
	const start = audio.currentTime;
	for (const [i, hz] of [587, 880].entries()) {
		const tone = audio.createOscillator();
		const gain = audio.createGain();
		const at = start + i * 0.13;
		tone.frequency.value = hz;
		gain.gain.setValueAtTime(0, at);
		gain.gain.linearRampToValueAtTime(0.07, at + 0.015);
		gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.42);
		tone.connect(gain).connect(audio.destination);
		tone.start(at);
		tone.stop(at + 0.45);
	}
}
/** Only signals. The window never comes forward by itself. */
export function alertUser() {
	const { sound, flash } = current();
	if (sound) chime();
	if (flash && !document.hasFocus())
		void ipc.window("attention").catch(() => {});
}
