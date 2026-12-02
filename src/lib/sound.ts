// The completion sound: "Success shimmer", a quick rising C-E-G-C arpeggio.
// Synthesized live, so it's original and costs no asset file.

const MUTE_KEY = "easy2file.soundMuted";
let ctx: AudioContext | null = null;

export const isMuted = () => localStorage.getItem(MUTE_KEY) === "1";
export const setMuted = (muted: boolean) =>
  localStorage.setItem(MUTE_KEY, muted ? "1" : "0");

const hz = (midi: number) => 440 * Math.pow(2, (midi - 69) / 12);

function strike(c: AudioContext, out: AudioNode, t: number, freq: number) {
  // [frequency ratio, gain, decay seconds]
  const partials: [number, number, number][] = [
    [1, 1, 0.9],
    [2, 0.3, 0.5],
    [3, 0.1, 0.25],
  ];
  const note = c.createGain();
  note.gain.value = 0.22;
  note.connect(out);
  for (const [ratio, gain, decay] of partials) {
    const osc = c.createOscillator();
    osc.frequency.value = freq * ratio;
    const env = c.createGain();
    env.gain.setValueAtTime(0, t);
    env.gain.linearRampToValueAtTime(gain, t + 0.004);
    env.gain.exponentialRampToValueAtTime(0.0001, t + decay);
    osc.connect(env).connect(note);
    osc.start(t);
    osc.stop(t + decay + 0.05);
  }
}

function roomReverb(c: AudioContext): ConvolverNode {
  const len = Math.floor(c.sampleRate * 1.2);
  const ir = c.createBuffer(2, len, c.sampleRate);
  for (let ch = 0; ch < 2; ch++) {
    const d = ir.getChannelData(ch);
    for (let i = 0; i < len; i++) d[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / len, 3);
  }
  const conv = c.createConvolver();
  conv.buffer = ir;
  return conv;
}

/**
 * WebKit only lets audio start during a click. Call this synchronously from the Convert
 * button's click handler; the chime that plays when the batch finishes then works.
 */
export function unlockAudio() {
  if (isMuted()) return;
  ctx ??= new AudioContext();
  if (ctx.state === "suspended") void ctx.resume();
  // A silent one-sample buffer fully "activates" the context in WebKit.
  const buf = ctx.createBuffer(1, 1, ctx.sampleRate);
  const src = ctx.createBufferSource();
  src.buffer = buf;
  src.connect(ctx.destination);
  src.start();
}

export async function playSuccess() {
  if (isMuted()) return;
  ctx ??= new AudioContext();
  if (ctx.state === "suspended") await ctx.resume();

  const master = ctx.createGain();
  master.gain.value = 0.6;
  master.connect(ctx.destination);
  const wet = ctx.createGain();
  wet.gain.value = 0.18;
  const reverb = roomReverb(ctx);
  reverb.connect(wet).connect(master);

  const bus = ctx.createGain();
  bus.connect(master);
  bus.connect(reverb);

  const t = ctx.currentTime + 0.02;
  [72, 76, 79, 84].forEach((n, i) => strike(ctx!, bus, t + i * 0.06, hz(n)));
}
