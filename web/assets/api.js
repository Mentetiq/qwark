// Transport for the UI. Inside the desktop exe, API calls and streams go through
// Tauri IPC to the in-process router — no ports and no HTTP server. The same file
// falls back to fetch/SSE when served by the loopback dev/test harness.

export class ApiError extends Error {
  constructor(message, code = 'error', status = 0) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.status = status;
  }
}

const tauri = (typeof window !== 'undefined' && window.__TAURI__) ? window.__TAURI__ : null;
export const isDesktop = Boolean(tauri && tauri.core && typeof tauri.core.invoke === 'function' && tauri.event);

function invoke(command, args) {
  return tauri.core.invoke(command, args);
}

function listen(eventName, handler) {
  return tauri.event.listen(eventName, handler);
}

function unwrapEnvelope(envelope) {
  if (envelope && envelope.ok === true) return envelope.data;
  throw new ApiError(
    (envelope && envelope.error) || 'Request failed',
    (envelope && envelope.code) || 'http_error',
    (envelope && envelope.status) || 0,
  );
}

async function request(path, { method = 'GET', body } = {}) {
  if (isDesktop) {
    let envelope;
    try {
      envelope = await invoke('qwark_api', { method, path, body: body ?? null });
    } catch {
      throw new ApiError('offline', 'ipc', 0);
    }
    return unwrapEnvelope(envelope);
  }

  let response;
  try {
    response = await fetch(path, {
      method,
      headers: body !== undefined ? { 'Content-Type': 'application/json' } : { Accept: 'application/json' },
      body: body !== undefined ? JSON.stringify(body) : undefined,
      cache: 'no-store',
    });
  } catch {
    throw new ApiError('offline', 'network', 0);
  }
  let payload = null;
  const text = await response.text();
  if (text) {
    try {
      payload = JSON.parse(text);
    } catch {
      payload = null;
    }
  }
  if (!response.ok) {
    const message = payload && typeof payload.error === 'string'
      ? payload.error
      : `Request failed (${response.status})`;
    throw new ApiError(message, (payload && payload.code) || 'http_error', response.status);
  }
  return payload;
}

export const api = {
  bootstrap: () => request('/api/bootstrap'),
  completeOnboarding: (payload) => request('/api/onboarding', { method: 'POST', body: payload }),
  resetOnboarding: () => request('/api/onboarding/reset', { method: 'POST', body: {} }),
  patchSetting: (key, value) => request('/api/settings', { method: 'PATCH', body: { key, value } }),
  listConversations: () => request('/api/conversations'),
  deleteConversation: (id) => request(`/api/conversations/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  listMessages: (id) => request(`/api/conversations/${encodeURIComponent(id)}/messages`),
  listSchedules: () => request('/api/schedules'),
  deleteSchedule: (id) => request(`/api/schedules/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  listMemories: () => request('/api/memories'),
  addMemory: (content) => request('/api/memories', { method: 'POST', body: { content } }),
  deleteMemory: (id) => request(`/api/memories/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  getSecrets: () => request('/api/secrets'),
  addSecret: (key) => request('/api/secrets', { method: 'POST', body: { key } }),
  deleteSecret: () => request('/api/secrets', { method: 'DELETE' }),
  testKey: () => request('/api/secrets/test', { method: 'POST', body: {} }),
  testLocal: () => request('/api/local/test', { method: 'POST', body: {} }),
  getAutostart: () => request('/api/autostart'),
  setAutostart: (enabled) => request('/api/autostart', { method: 'POST', body: { enabled } }),
  getGithub: () => request('/api/integrations/github'),
  saveGithubRepo: (defaultRepo) => request('/api/integrations/github', { method: 'PATCH', body: { default_repo: defaultRepo } }),
  saveGithubToken: (token) => request('/api/integrations/github/token', { method: 'POST', body: { token } }),
  deleteGithubToken: () => request('/api/integrations/github/token', { method: 'DELETE' }),
  testGithub: () => request('/api/integrations/github/test', { method: 'POST', body: {} }),
  exportData: () => request('/api/export'),
  clearHistory: () => request('/api/history/clear', { method: 'POST', body: { confirm: true } }),
};

// ------------------------------------------------------------------ neural TTS

/**
 * Synthesize speech with the local Piper voices. Resolves to a WAV Blob.
 * Desktop: raw bytes over Tauri IPC (`qwark_tts_speak`); browser harness:
 * `POST /api/tts`. Throws ApiError with code `tts_unavailable` when the Piper
 * runtime or a voice model is missing, or `tts_failed` when synthesis fails.
 */
export async function ttsSpeak(text, voice) {
  const clean = String(text || '').trim();
  if (!clean) throw new ApiError('There is nothing to speak.', 'tts_empty', 422);
  if (isDesktop) {
    let buffer;
    try {
      buffer = await invoke('qwark_tts_speak', { text: clean, voice: voice || null });
    } catch (error) {
      const message = typeof error === 'string' ? error : (error && error.message) || 'Speech synthesis failed';
      const unavailable = /not installed|not found|unavailable|unknown voice|could not start the voice/i.test(message);
      throw new ApiError(message, unavailable ? 'tts_unavailable' : 'tts_failed', 0);
    }
    return new Blob([buffer], { type: 'audio/wav' });
  }
  let response;
  try {
    response = await fetch('/api/tts', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'audio/wav' },
      body: JSON.stringify({ text: clean, voice: voice || null }),
      cache: 'no-store',
    });
  } catch {
    throw new ApiError('offline', 'network', 0);
  }
  if (!response.ok) {
    let payload = null;
    const raw = await response.text();
    try { payload = JSON.parse(raw); } catch { payload = null; }
    const code = (payload && payload.code) || (response.status === 503 ? 'tts_unavailable' : 'tts_failed');
    throw new ApiError((payload && payload.error) || `Speech synthesis failed (${response.status})`, code, response.status);
  }
  return response.blob();
}

// ------------------------------------------------------------- desktop shell

/** Resize/reposition the native overlay window (corner, panel, notice, settings, onboarding). */
export function setWindowMode(mode) {
  if (!isDesktop) return Promise.resolve(null);
  return invoke('qwark_set_mode', { mode }).catch(() => null);
}

export function focusWindow() {
  if (isDesktop) invoke('qwark_focus').catch(() => {});
}

export function minimizeWindow() {
  if (isDesktop) invoke('qwark_minimize').catch(() => {});
}

export function quitApp() {
  if (isDesktop) invoke('qwark_quit').catch(() => {});
}

/** Tray menu, tray clicks, the system-wide hotkey and second-launch wake-ups. */
export function subscribeShell({ onHotkey, onTray }) {
  if (!isDesktop) return () => {};
  let closed = false;
  const unlisteners = [];
  (async () => {
    try {
      const offHotkey = await listen('qwark:hotkey', () => {
        if (!closed) onHotkey?.();
      });
      const offTray = await listen('qwark:tray', (event) => {
        if (closed) return;
        const payload = (event && event.payload) || {};
        if (payload.action) onTray?.(payload.action, payload);
      });
      if (closed) {
        try { offHotkey(); } catch { /* ignore */ }
        try { offTray(); } catch { /* ignore */ }
        return;
      }
      unlisteners.push(offHotkey, offTray);
    } catch {
      // Shell events are optional; the in-window controls keep working.
    }
  })();
  return () => {
    closed = true;
    while (unlisteners.length) {
      try { unlisteners.pop()(); } catch { /* ignore */ }
    }
  };
}

let tauriStreamSeq = 0;

function streamChatDesktop({ conversationId = null, text, editMessageId = null, signal, onEvent }) {
  const streamId = `chat-${Date.now()}-${++tauriStreamSeq}`;
  return new Promise((resolve, reject) => {
    let settled = false;
    let unlisten = null;
    let abortHandler = null;

    const cleanup = () => {
      if (unlisten) {
        try { unlisten(); } catch { /* already removed */ }
        unlisten = null;
      }
      if (signal && abortHandler) {
        try { signal.removeEventListener('abort', abortHandler); } catch { /* ignore */ }
        abortHandler = null;
      }
    };

    const finish = (error) => {
      if (settled) return;
      settled = true;
      cleanup();
      if (error) reject(error);
      else resolve();
    };

    (async () => {
      try {
        unlisten = await listen('qwark:chat', (event) => {
          const payload = event && event.payload ? event.payload : {};
          if (payload.streamId !== streamId || settled) return;
          if (payload.event === 'done') {
            finish();
            return;
          }
          onEvent(payload.event, payload.data);
        });
      } catch {
        finish(new ApiError('offline', 'ipc', 0));
        return;
      }
      if (settled) {
        cleanup();
        return;
      }
      if (signal) {
        abortHandler = () => {
          const stop = () => { invoke('qwark_stop_chat', { streamId }).catch(() => {}); };
          stop();
          // If Stop was pressed in the same tick as sending, the stream may not be
          // registered yet; a second cooperative cancel closes that tiny race.
          window.setTimeout(stop, 120);
        };
        if (signal.aborted) {
          finish();
          return;
        }
        signal.addEventListener('abort', abortHandler, { once: true });
      }
      try {
        const envelope = await invoke('qwark_stream_chat', {
          streamId,
          conversationId: conversationId ?? null,
          text,
          editMessageId: editMessageId ?? null,
        });
        if (envelope && envelope.ok === false) {
          finish(new ApiError(envelope.error || 'Request failed', envelope.code || 'http_error', envelope.status || 0));
        }
      } catch {
        finish(new ApiError('offline', 'ipc', 0));
      }
    })();
  });
}

/**
 * Stream a chat reply. `onEvent(name, payload)` fires for each event.
 * Abort with `signal`; the returned promise resolves once the stream is done.
 */
export async function streamChat(options) {
  if (isDesktop) return streamChatDesktop(options);
  const { conversationId = null, text, editMessageId = null, signal, onEvent } = options;
  let response;
  try {
    response = await fetch('/api/chat', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream' },
      body: JSON.stringify({
        conversation_id: conversationId,
        text,
        ...(editMessageId ? { edit_message_id: editMessageId } : {}),
      }),
      signal,
      cache: 'no-store',
    });
  } catch (error) {
    if (error && error.name === 'AbortError') throw error;
    throw new ApiError('offline', 'network', 0);
  }
  if (!response.ok) {
    let payload = null;
    const raw = await response.text();
    try { payload = JSON.parse(raw); } catch { payload = null; }
    const message = payload && typeof payload.error === 'string' ? payload.error : `Request failed (${response.status})`;
    throw new ApiError(message, (payload && payload.code) || 'http_error', response.status);
  }
  if (!response.body) {
    throw new ApiError('Streaming is not supported by this browser.', 'no_stream', 0);
  }

  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';

  const dispatch = (block) => {
    let name = 'message';
    const data = [];
    for (const rawLine of block.split('\n')) {
      const line = rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine;
      if (!line || line.startsWith(':')) continue;
      if (line.startsWith('event:')) {
        name = line.slice(6).trim();
      } else if (line.startsWith('data:')) {
        data.push(line.slice(5).trimStart());
      }
    }
    if (!data.length) return;
    let payload = null;
    try {
      payload = JSON.parse(data.join('\n'));
    } catch {
      return;
    }
    onEvent(name, payload);
  };

  const drain = (flushAll) => {
    let index = buffer.indexOf('\n\n');
    while (index !== -1) {
      const block = buffer.slice(0, index);
      buffer = buffer.slice(index + 2);
      dispatch(block);
      index = buffer.indexOf('\n\n');
    }
    if (flushAll && buffer.trim()) {
      dispatch(buffer);
      buffer = '';
    }
  };

  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true }).replaceAll('\r\n', '\n');
      drain(false);
    }
    buffer += decoder.decode();
    drain(true);
  } finally {
    try { reader.releaseLock(); } catch { /* already released */ }
  }
}

/** Subscribe to due-schedule notifications. Returns a function that closes the stream. */
export function subscribeEvents({ onNotification, onStateChange }) {
  if (isDesktop) {
    let closed = false;
    let unlisten = null;
    (async () => {
      try {
        const off = await listen('qwark:notification', (event) => {
          if (closed) return;
          const payload = event && event.payload ? event.payload : {};
          if (payload.schedule) onNotification?.(payload.schedule);
        });
        if (closed) {
          try { off(); } catch { /* ignore */ }
          return;
        }
        unlisten = off;
        onStateChange?.('open');
      } catch {
        onStateChange?.('error');
      }
    })();
    return () => {
      closed = true;
      if (unlisten) {
        try { unlisten(); } catch { /* ignore */ }
        unlisten = null;
      }
    };
  }

  let source = null;
  let closed = false;

  const connect = () => {
    if (closed) return;
    source = new EventSource('/api/events');
    source.onopen = () => onStateChange?.('open');
    source.onerror = () => {
      onStateChange?.('reconnecting');
    };
    source.addEventListener('notification', (event) => {
      try {
        const payload = JSON.parse(event.data);
        if (payload && payload.schedule) onNotification?.(payload.schedule);
      } catch {
        // Ignore malformed events; a reload will resync schedules.
      }
    });
  };

  connect();
  return () => {
    closed = true;
    if (source) source.close();
  };
}
