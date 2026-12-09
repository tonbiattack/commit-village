/**
 * Tiny synthesized sound effects.
 *
 * Everything is generated with oscillators so the app ships without audio
 * assets and stays under the CSP (`script-src 'self'`). Sounds are opt-in
 * through the `sound` setting and are skipped while the window is hidden.
 */

type Wave = OscillatorType;

interface Note {
  frequency: number;
  /** Delay in seconds from the start of the effect. */
  delay: number;
  /** Length in seconds. */
  length: number;
  wave?: Wave;
  volume?: number;
}

const EFFECTS = {
  coin: [
    { frequency: 1318.5, delay: 0, length: 0.07, wave: "triangle", volume: 0.18 },
    { frequency: 1760, delay: 0.06, length: 0.12, wave: "triangle", volume: 0.14 },
  ],
  click: [{ frequency: 660, delay: 0, length: 0.04, wave: "square", volume: 0.05 }],
  levelUp: [
    { frequency: 523.25, delay: 0, length: 0.12, volume: 0.16 },
    { frequency: 659.25, delay: 0.1, length: 0.12, volume: 0.16 },
    { frequency: 783.99, delay: 0.2, length: 0.14, volume: 0.16 },
    { frequency: 1046.5, delay: 0.32, length: 0.3, volume: 0.14 },
  ],
  unlock: [
    { frequency: 880, delay: 0, length: 0.1, wave: "triangle", volume: 0.14 },
    { frequency: 1174.66, delay: 0.08, length: 0.1, wave: "triangle", volume: 0.13 },
    { frequency: 1567.98, delay: 0.16, length: 0.22, wave: "triangle", volume: 0.12 },
  ],
  daily: [
    { frequency: 392, delay: 0, length: 0.1, volume: 0.12 },
    { frequency: 523.25, delay: 0.09, length: 0.1, volume: 0.13 },
    { frequency: 659.25, delay: 0.18, length: 0.18, volume: 0.13 },
  ],
} satisfies Record<string, Note[]>;

export type EffectName = keyof typeof EFFECTS;

export class Sfx {
  private context: AudioContext | null = null;
  private enabled = false;

  setEnabled(enabled: boolean): void {
    this.enabled = enabled;
  }

  play(name: EffectName): void {
    if (!this.enabled || document.hidden) return;
    const context = this.context ?? this.createContext();
    if (!context) return;
    if (context.state === "suspended") void context.resume();
    for (const note of EFFECTS[name]) this.schedule(context, note);
  }

  private createContext(): AudioContext | null {
    try {
      this.context = new AudioContext();
      return this.context;
    } catch {
      return null;
    }
  }

  private schedule(context: AudioContext, note: Note): void {
    const start = context.currentTime + note.delay;
    const end = start + note.length;
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    oscillator.type = note.wave ?? "sine";
    oscillator.frequency.setValueAtTime(note.frequency, start);
    // Short attack, exponential-ish decay: reads as a soft chime instead of a beep.
    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.exponentialRampToValueAtTime(note.volume ?? 0.12, start + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001, end);
    oscillator.connect(gain).connect(context.destination);
    oscillator.start(start);
    oscillator.stop(end + 0.02);
  }
}
