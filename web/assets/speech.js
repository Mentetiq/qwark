// Voice adapter.
// Replies are voiced by Qwark's local Piper neural voices: the Rust backend
// synthesizes a WAV clip (Tauri IPC in the desktop exe, POST /api/tts in the
// browser harness) and this service plays it with a plain HTMLAudioElement at
// the configured volume. Microphone input still uses SpeechRecognition when
// the WebView2 runtime exposes it. The wake/notification chime is a tiny
// WebAudio oscillator that follows the same volume (0 = silent).

import { SPEECH_LOCALES } from './i18n.js';
import { ttsSpeak } from './api.js';

export class SpeechService {
  constructor() {
    this.Recognition = typeof window !== 'undefined'
      ? (window.SpeechRecognition || window.webkitSpeechRecognition || null)
      : null;
    this.recognition = null;
    this.token = 0;
    this.audio = null;
    this.audioUrl = null;
    this.audioContext = null;
    this.available = true;
  }

  get ttsSupported() {
    return this.available;
  }

  get sttSupported() {
    return Boolean(this.Recognition);
  }

  localeFor(language) {
    return SPEECH_LOCALES[language] || SPEECH_LOCALES.en;
  }

  markUnavailable() {
    this.available = false;
  }

  /**
   * Speak `text` with the neural voice profile `voice`. Only the latest call
   * wins; a superseded synthesis or stopSpeaking() bumps the generation token.
   * Returns false without calling the backend when muted or the volume is 0.
   */
  speak(text, { voice = 'en-ryan', volume = 1, muted = false, onStart, onEnd } = {}) {
    const level = Math.max(0, Math.min(1, Number(volume) || 0));
    const clean = String(text || '').replace(/\s+/g, ' ').trim();
    this.stopSpeaking();
    if (muted || level <= 0 || !clean) {
      onEnd?.(muted || level <= 0 ? 'muted' : 'empty');
      return false;
    }
    if (!this.available) {
      onEnd?.('unavailable');
      return false;
    }
    const token = ++this.token;
    const finish = (reason) => {
      if (token !== this.token) return;
      this.releaseAudio();
      onEnd?.(reason);
    };
    (async () => {
      let blob;
      try {
        blob = await ttsSpeak(clean, voice);
      } catch (error) {
        if (token !== this.token) return;
        if (error && error.code === 'tts_unavailable') {
          this.available = false;
          finish('unavailable');
        } else {
          finish(error && error.code === 'tts_empty' ? 'empty' : 'error');
        }
        return;
      }
      if (token !== this.token) return;
      try {
        const url = URL.createObjectURL(blob);
        const audio = new Audio(url);
        audio.volume = level;
        this.audio = audio;
        this.audioUrl = url;
        audio.onended = () => finish('ended');
        audio.onerror = () => finish('error');
        onStart?.();
        try {
          await audio.play();
        } catch {
          finish('blocked');
        }
      } catch {
        finish('error');
      }
    })();
    return true;
  }

  releaseAudio() {
    if (this.audio) {
      this.audio.onended = null;
      this.audio.onerror = null;
      try { this.audio.pause(); } catch { /* already stopped */ }
      this.audio = null;
    }
    if (this.audioUrl) {
      try { URL.revokeObjectURL(this.audioUrl); } catch { /* already revoked */ }
      this.audioUrl = null;
    }
  }

  stopSpeaking() {
    this.token += 1;
    this.releaseAudio();
  }

  isSpeaking() {
    return Boolean(this.audio && !this.audio.paused && !this.audio.ended);
  }

  startListening({ language = 'en', onInterim, onFinal, onError, onEnd } = {}) {
    if (!this.sttSupported) {
      onError?.('unsupported');
      return false;
    }
    this.stopListening();
    this.stopSpeaking();
    let recognition;
    try {
      recognition = new this.Recognition();
    } catch {
      onError?.('start-failed');
      return false;
    }
    recognition.lang = this.localeFor(language);
    recognition.interimResults = true;
    recognition.continuous = false;
    recognition.maxAlternatives = 1;
    let finalText = '';
    let finalSent = false;
    recognition.onresult = (event) => {
      let interim = '';
      for (let i = event.resultIndex; i < event.results.length; i += 1) {
        const result = event.results[i];
        const transcript = result[0] ? result[0].transcript : '';
        if (result.isFinal) finalText += transcript;
        else interim += transcript;
      }
      const combined = `${finalText} ${interim}`.replace(/\s+/g, ' ').trim();
      onInterim?.(combined);
      if (finalText.trim() && !finalSent) {
        finalSent = true;
        onFinal?.(finalText.trim());
      }
    };
    recognition.onerror = (event) => {
      onError?.(event?.error || 'error');
    };
    recognition.onend = () => {
      if (this.recognition === recognition) this.recognition = null;
      onEnd?.();
    };
    this.recognition = recognition;
    try {
      recognition.start();
    } catch {
      this.recognition = null;
      onError?.('start-failed');
      return false;
    }
    return true;
  }

  stopListening() {
    const recognition = this.recognition;
    this.recognition = null;
    if (recognition) {
      try { recognition.stop(); } catch { /* already stopped */ }
    }
  }

  isListening() {
    return Boolean(this.recognition);
  }

  /** Short synthesised chord; silent at volume 0, failures (autoplay, no device) are swallowed. */
  chime(kind = 'wake', volume = 1) {
    const level = Math.max(0, Math.min(1, Number(volume) || 0));
    if (level <= 0) return;
    try {
      const AudioCtor = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtor) return;
      if (!this.audioContext) this.audioContext = new AudioCtor();
      const ctx = this.audioContext;
      if (ctx.state === 'suspended') ctx.resume().catch(() => {});
      const notes = kind === 'due'
        ? [[784, 0], [988, 0.14], [1175, 0.28], [988, 0.48], [1175, 0.62]]
        : [[660, 0], [990, 0.09]];
      const now = ctx.currentTime + 0.02;
      for (const [freq, offset] of notes) {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(freq, now + offset);
        gain.gain.setValueAtTime(0.0001, now + offset);
        gain.gain.exponentialRampToValueAtTime((kind === 'due' ? 0.11 : 0.075) * level, now + offset + 0.025);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + offset + 0.32);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now + offset);
        osc.stop(now + offset + 0.36);
      }
    } catch {
      // Sound is a nicety, never a blocker.
    }
  }
}
