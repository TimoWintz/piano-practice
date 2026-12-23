// A small synth in the window, for takes played on the computer keyboard:
// the notes sound as the keys are pressed, without the delay of a MIDI
// software synth, and the count-in clicks sound with them.

export type MidiNote = { on: boolean; pitch: number; velocity: number };

/** A note-on or note-off message (a note-on at velocity 0 is an off). */
export function parseNote(bytes: number[]): MidiNote | null {
  const [status, pitch, velocity] = bytes;
  const kind = status & 0xf0;
  if (bytes.length < 3 || (kind !== 0x90 && kind !== 0x80)) return null;
  return { on: kind === 0x90 && velocity > 0, pitch, velocity };
}

export function frequency(pitch: number): number {
  return 440 * 2 ** ((pitch - 69) / 12);
}

interface Voice {
  osc: OscillatorNode;
  gain: GainNode;
}

export class Synth {
  private ctx: AudioContext | null = null;
  private out: GainNode | null = null;
  private wave: PeriodicWave | null = null;
  private voices = new Map<number, Voice>();

  /** Start (or wake) the audio; call from a key press or a click. */
  start() {
    if (!this.ctx) {
      const ctx = new AudioContext({ latencyHint: "interactive" });
      this.out = ctx.createGain();
      this.out.gain.value = 0.3;
      this.out.connect(ctx.destination);
      // A few harmonics falling off quickly: brighter than a sine, softer
      // than a square.
      const harmonics = [0, 1, 0.45, 0.2, 0.12, 0.06, 0.03];
      this.wave = ctx.createPeriodicWave(new Float32Array(harmonics.length), Float32Array.from(harmonics));
      this.ctx = ctx;
    }
    void this.ctx.resume();
  }

  /** Play a MIDI note-on or note-off; other messages are ignored. */
  midi(bytes: number[]) {
    const n = parseNote(bytes);
    if (!n) return;
    if (n.on) this.noteOn(n.pitch, n.velocity);
    else this.noteOff(n.pitch);
  }

  private noteOn(pitch: number, velocity: number) {
    const ctx = this.ctx;
    if (!ctx || !this.out || !this.wave) return;
    this.noteOff(pitch);
    const t = ctx.currentTime;
    const peak = 0.25 * (velocity / 127);
    const osc = ctx.createOscillator();
    osc.setPeriodicWave(this.wave);
    osc.frequency.value = frequency(pitch);
    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0, t);
    gain.gain.linearRampToValueAtTime(peak, t + 0.005);
    // A struck string fades while held, faster for high notes.
    gain.gain.setTargetAtTime(0, t + 0.005, pitch > 72 ? 0.5 : 1.2);
    osc.connect(gain).connect(this.out);
    osc.start(t);
    osc.onended = () => gain.disconnect();
    this.voices.set(pitch, { osc, gain });
  }

  private noteOff(pitch: number) {
    const v = this.voices.get(pitch);
    const ctx = this.ctx;
    if (!v || !ctx) return;
    this.voices.delete(pitch);
    const t = ctx.currentTime;
    v.gain.gain.cancelScheduledValues(t);
    v.gain.gain.setValueAtTime(v.gain.gain.value, t);
    v.gain.gain.setTargetAtTime(0, t, 0.04);
    v.osc.stop(t + 0.3);
  }

  /** Stop every sounding note. */
  allOff() {
    for (const p of [...this.voices.keys()]) this.noteOff(p);
  }

  /** A count-in or metronome click; the first beat of a bar is higher.
   * While a microphone listens to the piano, clicks are above the sounds it
   * goes by (CUTOFF in crates/hearing/src/resample.rs), and start softly
   * enough to stay there. */
  click(accent: boolean, listening = false) {
    const ctx = this.ctx;
    if (!ctx || !this.out) return;
    const t = ctx.currentTime;
    const osc = ctx.createOscillator();
    osc.frequency.value = listening ? (accent ? 8000 : 6500) : accent ? 2000 : 1500;
    const gain = ctx.createGain();
    const peak = accent ? 0.5 : 0.35;
    if (listening) {
      gain.gain.setValueAtTime(0.001, t);
      gain.gain.exponentialRampToValueAtTime(peak, t + 0.005);
    } else {
      gain.gain.setValueAtTime(peak, t);
    }
    gain.gain.exponentialRampToValueAtTime(0.001, t + 0.04);
    osc.connect(gain).connect(this.out);
    osc.start(t);
    osc.stop(t + 0.05);
    osc.onended = () => gain.disconnect();
  }
}
