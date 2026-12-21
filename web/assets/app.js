// Qwark UI controller: router, onboarding, corner stage, chat state machine,
// settings window, design-system check page and event-driven notifications.

import {
  api, ApiError, streamChat, subscribeEvents, subscribeShell,
  isDesktop, setWindowMode, focusWindow, minimizeWindow, quitApp,
} from './api.js';
import {
  t, setLanguage, getLanguage, LANGUAGES, langMeta, langName, speechLocale,
  formatRelativeDate, formatScheduleWhen, formatClock, formatIsoDate,
} from './i18n.js';
import { SpeechService } from './speech.js';
import { icon, brandMark, mascotSvg, esc, clampText, downloadJson } from './ui.js';
import {
  SECTIONS, SECTION_IDS, sectionById, getOptions, isItemVisible, itemSearchText,
} from './settings-schema.js';

const root = document.getElementById('app');
const overlayRoot = document.getElementById('overlay-root');
const toastRoot = document.getElementById('toast-root');
const liveRegion = document.getElementById('live-region');
const speech = new SpeechService();

// Inside the desktop exe the same page is the tray flyout window. `data-win-mode`
// mirrors the native window shape: corner = resting (the tray icon is the mascot,
// the window is hidden), panel/notice = flyout above the tray icon, settings and
// onboarding = centred window. `--tail-x` is set from the native reply so the
// panel tail points at the icon.
if (isDesktop) document.documentElement.classList.add('is-desktop');

let appliedWindowMode = null;
let noticeActive = false;
let noticeTimer = null;
let shellUnsubscribe = null;
// Flyout entrance: runs once when the panel opens with the pointer, never on
// re-renders inside the open panel and never for the keyboard shortcut.
const PANEL_ENTER_MS = 220;
let panelEnterTimer = 0;
let suppressPanelMotion = false;

const CHIP_KEYS = ['chip.sad', 'chip.time', 'chip.weather'];
const TEXT_SCALES = { small: 0.92, medium: 1, large: 1.1 };

function freshState() {
  return {
    view: 'loading', bootError: null, boot: null,
    settings: {}, onboardingDone: false, info: {}, voices: [], schedules: [], memories: [],
    conversations: [], messages: [], currentConversationId: null, messagesLoading: false,
    panelOpen: false, historyOpen: false, historyLoading: false, historyError: '',
    chatState: 'idle', draft: '', streaming: null, speakingMessageId: null, micSession: 0,
    // { messageId, conversationId, previousDraft } while a sent user message is being edited.
    editing: null,
    onboardingStep: 1,
    onboardingDraft: { mode: 'local', language: 'en', user_name: '', address: 'neutral', address_custom: '' },
    onboardingError: '', onboardingSubmitting: false,
    settingsSection: 'communication', settingsQuery: '',
    secretsOverview: null, githubInfo: null, githubLogin: null, githubResult: null, githubBusy: null,
    keyResults: {}, autostart: null, autostartBusy: false,
    memoriesLoading: false, schedulesLoading: false, exporting: false,
    confirm: null, designTheme: null, toasts: [], eventState: 'connecting',
  };
}

let state = freshState();
let toastSeq = 0;
const toastTimers = new Map();
let collapseTimer = null;
let tempSeq = 0;
let confirmReturnFocus = null;
let extrasPromise = null;
let eventUnsubscribe = null;
let bootedOnce = false;

// ------------------------------------------------------------------ utilities

function friendlyError(error) {
  if (!error) return t('error');
  if (error instanceof ApiError) {
    if (error.code === 'network' || error.status === 0) return t('toast.connection');
    return error.message || t('error');
  }
  return error.message || t('error');
}

function focusSoon(selector, options = {}) {
  window.requestAnimationFrame(() => {
    const el = document.querySelector(selector);
    if (el && typeof el.focus === 'function') {
      try { el.focus({ preventScroll: true, ...options }); } catch { el.focus(); }
    }
  });
}

function announce(message) {
  if (!liveRegion) return;
  liveRegion.textContent = '';
  window.setTimeout(() => { liveRegion.textContent = message; }, 30);
}

function setRoute(hash, replace = false) {
  if (!hash || location.hash === hash) return;
  try {
    if (replace) history.replaceState(null, '', hash);
    else history.pushState(null, '', hash);
  } catch {
    location.hash = hash;
  }
}

function applyDocumentPreferences() {
  const s = state.settings || {};
  const lang = s['ui.interface_language'] || 'en';
  setLanguage(lang);
  document.documentElement.lang = lang;
  let theme = s['ui.theme'] || 'system';
  if (state.view === 'design' && state.designTheme) theme = state.designTheme;
  if (theme === 'system') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  const scale = TEXT_SCALES[s['ui.text_size']] ?? 1;
  document.documentElement.style.setProperty('--text-scale', String(scale));
  document.body.classList.toggle('reduce-motion', Boolean(s['ui.power_save']));
}

function upsertConversation(conversation) {
  if (!conversation || !conversation.id) return;
  const rest = state.conversations.filter((c) => c.id !== conversation.id);
  rest.unshift(conversation);
  rest.sort((a, b) => String(b.updated_at || '').localeCompare(String(a.updated_at || '')));
  state.conversations = rest;
}

// ----------------------------------------------------------------- data loads

async function loadBootstrap({ initial = false } = {}) {
  try {
    const boot = await api.bootstrap();
    applyBootstrap(boot);
    state.bootError = null;
    if (initial) {
      routeInitial();
      startEventsOnce();
      refreshExtrasInBackground();
    }
    renderApp();
  } catch (error) {
    if (initial) {
      state.bootError = error;
      state.view = 'boot-error';
      renderApp();
    } else {
      showToast({ kind: 'error', message: friendlyError(error) });
    }
  }
}

function applyBootstrap(boot) {
  state.boot = boot;
  state.settings = { ...(boot.settings || {}) };
  state.onboardingDone = Boolean(boot.onboarding_done);
  state.info = boot.info || {};
  state.voices = boot.voices || [];
  state.schedules = boot.schedules || [];
  state.memories = boot.memories || [];
  state.conversations = boot.conversations || [];
}

function syncOnboardingDraft() {
  const s = state.settings || {};
  const lang = LANGUAGES.some((l) => l.code === s['ui.interface_language']) ? s['ui.interface_language'] : 'en';
  const address = ['neutral', 'name', 'ty', 'vy', 'custom'].includes(s['persona.address']) ? s['persona.address'] : 'neutral';
  state.onboardingDraft = {
    mode: s['onboarding.mode'] === 'keys' ? 'keys' : 'local',
    language: lang,
    user_name: s['persona.user_name'] || '',
    address,
    address_custom: s['persona.address_custom'] || '',
  };
  state.onboardingStep = 1;
  state.onboardingError = '';
  state.onboardingSubmitting = false;
  state.settings['ui.interface_language'] = lang;
}

function routeInitial() {
  const hash = location.hash || '';
  if (hash === '#/design') {
    state.view = 'design';
    return;
  }
  if (!state.onboardingDone) {
    state.view = 'onboarding';
    syncOnboardingDraft();
    setRoute('#/onboarding', true);
    return;
  }
  const settingsMatch = hash.match(/^#\/settings\/([a-z]+)$/);
  if (settingsMatch && SECTION_IDS.includes(settingsMatch[1])) {
    state.view = 'settings';
    state.settingsSection = settingsMatch[1];
    state.settingsQuery = '';
    return;
  }
  state.view = 'chat';
  setRoute('#/chat', true);
}

function onLocationChange() {
  const hash = location.hash || '';
  if (hash === '#/design') {
    stopAll();
    state.view = 'design';
    renderApp();
    return;
  }
  if (!state.onboardingDone) {
    state.view = 'onboarding';
    renderApp();
    return;
  }
  const settingsMatch = hash.match(/^#\/settings\/([a-z]+)$/);
  if (settingsMatch && SECTION_IDS.includes(settingsMatch[1])) {
    if (state.view !== 'settings') stopAll();
    clearCollapseTimer();
    state.view = 'settings';
    state.settingsSection = settingsMatch[1];
    state.settingsQuery = '';
    state.panelOpen = false;
    state.historyOpen = false;
    renderApp();
    refreshExtrasInBackground();
    focusSoon('#settingsHeading');
    return;
  }
  state.view = 'chat';
  state.settingsQuery = '';
  renderApp();
  focusSoon('.mascot-dock');
}

function settingsContentHasFocus() {
  const content = document.getElementById('settingsContent');
  return Boolean(content && content.contains(document.activeElement));
}

function refreshExtrasInBackground() {
  if (!state.onboardingDone) return Promise.resolve();
  if (extrasPromise) return extrasPromise;
  extrasPromise = (async () => {
    // Keeper data can change outside the settings renderer (chat commands, notifications),
    // so refresh everything the custom settings blocks read whenever settings are opened.
    const results = await Promise.allSettled([
      api.getSecrets(), api.getGithub(), api.listSchedules(), api.listMemories(), api.getAutostart(),
    ]);
    if (results[0].status === 'fulfilled') state.secretsOverview = results[0].value;
    if (results[1].status === 'fulfilled') {
      state.githubInfo = results[1].value;
      if (!results[1].value.connected) state.githubLogin = null;
    }
    if (results[2].status === 'fulfilled') state.schedules = results[2].value.schedules || [];
    if (results[3].status === 'fulfilled') state.memories = results[3].value.memories || [];
    if (results[4].status === 'fulfilled') state.autostart = results[4].value;
    if (state.view === 'settings' && !settingsContentHasFocus()) refreshSettingsContent();
  })().finally(() => { extrasPromise = null; });
  return extrasPromise;
}

function refreshSettingsContent() {
  const content = document.getElementById('settingsContent');
  if (!content) return;
  content.innerHTML = settingsContentHtml();
}

function startEventsOnce() {
  if (eventUnsubscribe) return;
  eventUnsubscribe = subscribeEvents({
    onNotification: handleNotification,
    onStateChange: (status) => { state.eventState = status; },
  });
  if (!shellUnsubscribe) {
    shellUnsubscribe = subscribeShell({
      onHotkey: () => desktopHotkey(),
      onTray: (action, payload) => handleTrayAction(action, payload),
    });
  }
}

// ----------------------------------------------------- desktop window modes

function desiredWindowMode() {
  if (!isDesktop) return null;
  if (state.view === 'loading') return null;
  if (state.view === 'onboarding' || state.view === 'boot-error') return 'onboarding';
  if (state.view === 'settings' || state.view === 'design') return 'settings';
  if (state.panelOpen || state.historyOpen) return 'panel';
  if (noticeActive) return 'notice';
  return 'corner';
}

function syncWindowMode(force = false) {
  if (!isDesktop) return;
  const mode = desiredWindowMode();
  if (!mode) return;
  if (!force && mode === appliedWindowMode) return;
  const previous = appliedWindowMode;
  const enterPanel = mode === 'panel' && previous !== 'panel' && !suppressPanelMotion;
  appliedWindowMode = mode;
  document.documentElement.dataset.winMode = mode;
  setWindowMode(mode).then((reply) => {
    if (reply && typeof reply.tailX === 'number' && reply.tailX > 0) {
      document.documentElement.style.setProperty('--tail-x', `${Math.round(reply.tailX)}px`);
    }
    // `bottom` on Windows and bottom-panel Linux desktops (flyout above the tray
    // icon), `top` on macOS and top-bar Linux desktops (flyout below the menu bar).
    if (reply && (reply.tailSide === 'top' || reply.tailSide === 'bottom')) {
      document.documentElement.dataset.tailSide = reply.tailSide;
    }
    window.clearTimeout(panelEnterTimer);
    if (enterPanel) {
      // Armed only after the tail position is known so the panel grows out of the icon.
      document.documentElement.dataset.panelEnter = '1';
      panelEnterTimer = window.setTimeout(() => { delete document.documentElement.dataset.panelEnter; }, PANEL_ENTER_MS);
    } else {
      delete document.documentElement.dataset.panelEnter;
    }
  });
}

function showCornerNotice() {
  if (!isDesktop || state.view !== 'chat' || state.panelOpen) return;
  noticeActive = true;
  syncWindowMode();
  window.clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => { endCornerNotice(); }, 15500);
}

function endCornerNotice() {
  if (!noticeActive) return;
  noticeActive = false;
  window.clearTimeout(noticeTimer);
  noticeTimer = null;
  syncWindowMode();
}

function clearCornerNotice() {
  noticeActive = false;
  window.clearTimeout(noticeTimer);
  noticeTimer = null;
}

/** Global Ctrl+Alt+Q (registered by the desktop shell, also works in-window). */
function desktopHotkey() {
  if (state.view === 'onboarding' || state.view === 'loading' || state.view === 'boot-error') return;
  if (state.view === 'settings' || state.view === 'design') {
    syncWindowMode(true);
    return;
  }
  // Keyboard opens are instant: no entrance animation on a shortcut.
  suppressPanelMotion = true;
  try { togglePanel(); } finally { suppressPanelMotion = false; }
}

/** Tray icon clicks, tray menu entries and "second launch" wake-ups. */
function handleTrayAction(action, payload = {}) {
  const busyView = state.view === 'onboarding' || state.view === 'loading' || state.view === 'boot-error';
  switch (action) {
    case 'toggle':
      if (busyView) return;
      if (state.view === 'settings' || state.view === 'design') { focusWindow(); return; }
      togglePanel();
      break;
    case 'open':
      if (busyView) { focusWindow(); return; }
      if (state.view === 'settings' || state.view === 'design') { focusWindow(); return; }
      if (!state.panelOpen) openPanel();
      else focusWindow();
      break;
    case 'settings': {
      if (busyView) return;
      const already = state.view === 'settings';
      const section = already ? state.settingsSection : 'communication';
      openSettings(section);
      if (already) focusWindow();
      break;
    }
    case 'autostart':
      api.getAutostart().then((info) => {
        state.autostart = info;
        if (state.view === 'settings') refreshSettingsContent();
        showToast({ kind: 'success', message: info.enabled ? t('autostart.toastOn') : t('autostart.toastOff') });
        showCornerNotice();
      }).catch(() => {});
      break;
    default:
      void payload;
      break;
  }
}

function handleNotification(schedule) {
  if (!schedule) return;
  const kind = schedule.kind || 'reminder';
  const label = schedule.label || t(`auto.kind.${kind}`);
  const message = t(`notif.${kind}`, { label });
  showToast({ kind: 'notification', message, duration: 15000 });
  showCornerNotice();
  if (!state.settings['speech.muted']) speech.chime('due', speechVolume());
  if (state.chatState === 'idle') speakText(message, { messageId: null, auto: true });
  // Refresh the stored schedule list and, if the user is looking at it, the content.
  api.listSchedules().then((result) => {
    state.schedules = result.schedules || [];
    if (state.view === 'settings' && state.settingsSection === 'automation' && !settingsContentHasFocus()) {
      refreshSettingsContent();
    }
  }).catch(() => {});
}

// --------------------------------------------------------------------- toasts

function showToast({ kind = 'info', message, duration }) {
  const id = ++toastSeq;
  state.toasts.push({ id, kind, message: String(message ?? '') });
  if (state.toasts.length > 3) {
    const oldest = state.toasts.find((item) => item.kind !== 'notification') || state.toasts[0];
    if (oldest) dismissToast(oldest.id);
  }
  renderToasts();
  const fallback = kind === 'error' ? 6500 : kind === 'notification' ? 15000 : 3600;
  const timer = window.setTimeout(() => dismissToast(id), duration ?? fallback);
  toastTimers.set(id, timer);
  return id;
}

function dismissToast(id) {
  const timer = toastTimers.get(id);
  if (timer) window.clearTimeout(timer);
  toastTimers.delete(id);
  state.toasts = state.toasts.filter((item) => item.id !== id);
  renderToasts();
  if (noticeActive && !state.toasts.some((item) => item.kind === 'notification')) endCornerNotice();
}

function renderToasts() {
  if (!toastRoot) return;
  const iconName = { info: 'info', success: 'check', error: 'alert', notification: 'bell' };
  toastRoot.innerHTML = state.toasts.map((toast) => {
    const dismissible = toast.kind === 'notification' || toast.kind === 'error';
    const dismissLabel = toast.kind === 'notification' ? t('toast.notificationDismiss') : t('close');
    const dismiss = dismissible
      ? `<button type="button" class="toast-dismiss" data-action="toast-dismiss" data-toast-id="${toast.id}" aria-label="${esc(dismissLabel)}" title="${esc(dismissLabel)}">${icon('close', 16)}</button>`
      : '';
    return `<div class="toast toast--${esc(toast.kind)}" role="${toast.kind === 'error' ? 'alert' : 'status'}">
      <span class="toast-icon">${icon(iconName[toast.kind] || 'info', 18)}</span>
      <p class="toast-text">${esc(toast.message)}</p>${dismiss}
    </div>`;
  }).join('');
}

// ------------------------------------------------------------------- confirm UI

function openConfirm({ title, body, confirmLabel, cancelLabel, danger = true, onConfirm }) {
  confirmReturnFocus = document.activeElement;
  state.confirm = {
    title, body,
    confirmLabel: confirmLabel || t('confirm'),
    cancelLabel: cancelLabel || t('cancel'),
    danger, onConfirm,
  };
  renderOverlay();
  focusSoon('.modal-card [data-action="modal-cancel"]');
}

function closeConfirm({ restoreFocus = true } = {}) {
  const had = state.confirm;
  state.confirm = null;
  renderOverlay();
  if (had && restoreFocus && confirmReturnFocus && confirmReturnFocus.isConnected) {
    try { confirmReturnFocus.focus({ preventScroll: true }); } catch { /* element no longer focusable */ }
  }
  confirmReturnFocus = null;
}

function modalHtml() {
  const c = state.confirm;
  if (!c) return '';
  return `<div class="modal-layer">
    <div class="modal-scrim" data-action="modal-cancel"></div>
    <div class="modal-card" role="alertdialog" aria-modal="true" aria-labelledby="modalTitle" aria-describedby="modalBody">
      <span class="modal-icon ${c.danger ? 'is-danger' : ''}">${icon(c.danger ? 'alert' : 'info', 22)}</span>
      <h2 class="modal-title" id="modalTitle">${esc(c.title)}</h2>
      <p class="modal-body" id="modalBody">${esc(c.body)}</p>
      <div class="modal-actions">
        <button type="button" class="btn btn--secondary" data-action="modal-cancel">${esc(c.cancelLabel)}</button>
        <button type="button" class="btn ${c.danger ? 'btn--danger' : 'btn--primary'}" data-action="modal-confirm">${esc(c.confirmLabel)}</button>
      </div>
    </div>
  </div>`;
}

function renderOverlay() {
  if (overlayRoot) overlayRoot.innerHTML = modalHtml();
}

async function confirmModal(button) {
  const c = state.confirm;
  if (!c) return;
  if (button) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    button.innerHTML = `<span class="spinner" aria-hidden="true"></span><span>${esc(c.confirmLabel)}</span>`;
  }
  const cancelButton = document.querySelector('.modal-card [data-action="modal-cancel"]');
  if (cancelButton) cancelButton.disabled = true;
  try {
    await c.onConfirm?.();
  } catch (error) {
    showToast({ kind: 'error', message: friendlyError(error) });
  }
  if (state.confirm === c) closeConfirm();
}

// ----------------------------------------------------------------- render app

function renderApp() {
  applyDocumentPreferences();
  try {
    if (state.view === 'loading') {
      root.innerHTML = splashHtml();
      return;
    }
    if (state.view === 'boot-error') {
      root.innerHTML = bootErrorHtml();
      return;
    }
    if (state.view === 'onboarding') {
      renderOnboarding();
      return;
    }
    if (state.view === 'design') {
      root.innerHTML = designPageHtml();
      return;
    }
    if (state.view === 'settings') {
      renderSettings();
      return;
    }
    renderChatStage();
  } finally {
    syncWindowMode();
  }
}

/** Frameless title bar used by the desktop settings/onboarding windows. */
function deskTitlebar(subtitleKey, { closeAction, closeLabelKey }) {
  return `<div class="desk-titlebar" data-tauri-drag-region>
    <div class="desk-title-id" data-tauri-drag-region>
      ${brandMark('sm')}
      <span class="desk-title-name" data-tauri-drag-region>Qwark</span>
      <span class="desk-title-sep" aria-hidden="true" data-tauri-drag-region></span>
      <span class="desk-title-sub" data-tauri-drag-region>${esc(t(subtitleKey))}</span>
    </div>
    <div class="desk-win-buttons">
      <button type="button" class="desk-win-btn" data-action="win-minimize" aria-label="${esc(t('desk.minimize'))}" title="${esc(t('desk.minimize'))}">${icon('minus', 16)}</button>
      <button type="button" class="desk-win-btn desk-win-btn--close" data-action="${closeAction}" aria-label="${esc(t(closeLabelKey))}" title="${esc(t(closeLabelKey))}">${icon('close', 16)}</button>
    </div>
  </div>`;
}

function splashHtml() {
  return `<div class="splash" role="status" aria-live="polite">
    <div class="splash-aura">${mascotSvg('idle', 'mascot--splash')}</div>
    <p class="splash-text">${esc(t('loading'))}</p>
  </div>`;
}

function bootErrorHtml() {
  return `<main class="splash splash--error" id="main">
    <span class="modal-icon is-danger">${icon('alert', 24)}</span>
    <h1>${esc(t('boot.title'))}</h1>
    <p>${esc(t('boot.body'))}</p>
    <button type="button" class="btn btn--primary" data-action="boot-retry">${icon('refresh', 16)}<span>${esc(t('retry'))}</span></button>
  </main>`;
}

// ------------------------------------------------------------------ onboarding

function onboardingStepHtml() {
  const d = state.onboardingDraft;
  const step = state.onboardingStep;
  if (step === 1) {
    const card = (value, iconName, titleKey, descKey, badgeKey) => `
      <label class="choice-card ${d.mode === value ? 'is-selected' : ''}">
        <input type="radio" name="onbMode" value="${value}" data-onboarding-radio="mode" ${d.mode === value ? 'checked' : ''}>
        <span class="choice-icon">${icon(iconName, 20)}</span>
        <span class="choice-text">
          <span class="choice-title-row"><strong>${esc(t(titleKey))}</strong><span class="pill pill--accent">${esc(t(badgeKey))}</span></span>
          <span class="choice-desc">${esc(t(descKey))}</span>
        </span>
        <span class="choice-check">${icon('check', 16)}</span>
      </label>`;
    return `<h2 class="onb-step-title" id="onbStepTitle" tabindex="-1">${esc(t('onb.step1.title'))}</h2>
      <p class="onb-step-hint">${esc(t('onb.step1.hint'))}</p>
      <fieldset class="choice-list" aria-labelledby="onbStepTitle">
        <legend class="sr-only">${esc(t('onb.step1.title'))}</legend>
        ${card('local', 'shield', 'onb.local.title', 'onb.local.desc', 'onb.local.badge')}
        ${card('keys', 'key', 'onb.keys.title', 'onb.keys.desc', 'onb.keys.badge')}
      </fieldset>`;
  }
  if (step === 2) {
    return `<h2 class="onb-step-title" id="onbStepTitle" tabindex="-1">${esc(t('onb.step2.title'))}</h2>
      <p class="onb-step-hint">${esc(t('onb.step2.hint'))}</p>
      <fieldset class="lang-grid" aria-labelledby="onbStepTitle">
        <legend class="sr-only">${esc(t('onb.step2.title'))}</legend>
        ${LANGUAGES.map((lang) => `
          <label class="lang-option ${d.language === lang.code ? 'is-selected' : ''}">
            <input type="radio" name="onbLang" value="${lang.code}" data-onboarding-radio="language" ${d.language === lang.code ? 'checked' : ''}>
            <span class="lang-native">${esc(lang.native)}</span>
            <span class="lang-english">${esc(lang.english)}</span>
          </label>`).join('')}
      </fieldset>
      <div class="field-block">
        <label class="field-label" for="onbName">${esc(t('onb.name.label'))}</label>
        <input class="input" id="onbName" type="text" value="${esc(d.user_name)}" placeholder="${esc(t('onb.name.placeholder'))}" maxlength="80" autocomplete="name" data-onboarding-input="user_name">
        <p class="field-hint">${esc(t('onb.name.hint'))}</p>
      </div>`;
  }
  const options = [
    ['neutral', 'smile'], ['name', 'user'], ['ty', 'spark'], ['vy', 'shield'], ['custom', 'message'],
  ];
  return `<h2 class="onb-step-title" id="onbStepTitle" tabindex="-1">${esc(t('onb.step3.title'))}</h2>
    <p class="onb-step-hint">${esc(t('onb.step3.hint'))}</p>
    <fieldset class="choice-list choice-list--compact" aria-labelledby="onbStepTitle">
      <legend class="sr-only">${esc(t('onb.step3.title'))}</legend>
      ${options.map(([value, iconName]) => `
        <label class="choice-card choice-card--row ${d.address === value ? 'is-selected' : ''}">
          <input type="radio" name="onbAddress" value="${value}" data-onboarding-radio="address" ${d.address === value ? 'checked' : ''}>
          <span class="choice-icon">${icon(iconName, 18)}</span>
          <span class="choice-text"><strong>${esc(t(`onb.addr.${value}`))}</strong><span class="choice-desc">${esc(t(`onb.addr.${value}Desc`))}</span></span>
          <span class="choice-check">${icon('check', 16)}</span>
        </label>`).join('')}
    </fieldset>
    <div class="field-block" id="customAddressBlock" ${d.address === 'custom' ? '' : 'hidden'}>
      <label class="field-label" for="onbCustom">${esc(t('onb.addr.customPlaceholder'))}</label>
      <input class="input" id="onbCustom" type="text" value="${esc(d.address_custom)}" placeholder="${esc(t('onb.addr.customPlaceholder'))}" maxlength="80" autocomplete="off" data-onboarding-input="address_custom">
    </div>`;
}

function renderOnboarding() {
  const step = state.onboardingStep;
  const d = state.onboardingDraft;
  const titles = { 1: 'onb.step1.title', 2: 'onb.step2.title', 3: 'onb.step3.title' };
  root.innerHTML = `<div class="stage onboarding-stage">
    <div class="ambient ambient--onboarding" aria-hidden="true"><span class="ambient-blob blob-a"></span><span class="ambient-blob blob-b"></span><span class="ambient-blob blob-c"></span><span class="ambient-grid"></span></div>
    ${isDesktop ? deskTitlebar('desk.onboarding', { closeAction: 'win-quit', closeLabelKey: 'desk.quit' }) : ''}
    <header class="onb-top">
      <div class="brand-lockup">${brandMark('md')}<span class="brand-word">Qwark</span></div>
      <span class="onb-top-kicker">${esc(t('onb.brandKicker'))}</span>
    </header>
    <main class="onb-layout" id="main">
      <section class="onb-story">
        <span class="eyebrow">${icon('spark', 13)} ${esc(t('onb.brandKicker'))}</span>
        <h1 class="onb-headline">${esc(t('onb.title'))}</h1>
        <p class="onb-lede">${esc(t('onb.lede'))}</p>
        <div class="onb-hero">
          <span class="onb-hero-ring ring-a" aria-hidden="true"></span>
          <span class="onb-hero-ring ring-b" aria-hidden="true"></span>
          <span class="onb-hero-glow" aria-hidden="true"></span>
          ${mascotSvg('idle', 'mascot--hero')}
        </div>
        <ul class="onb-points" role="list">
          <li>${icon('shield', 16)}<span>${esc(t('onb.point.private'))}</span></li>
          <li>${icon('headphones', 16)}<span>${esc(t('onb.point.voice'))}</span></li>
        </ul>
      </section>
      <form class="onb-card" id="onboardingForm" novalidate>
        <div class="onb-progress-head">
          <span class="step-count">${esc(t('onb.step', { n: step }))}</span>
          <div class="progress-track" role="progressbar" aria-label="${esc(t('onb.progress', { n: step }))}" aria-valuemin="1" aria-valuemax="3" aria-valuenow="${step}"><span style="width:${Math.round((step / 3) * 100)}%"></span></div>
        </div>
        <div class="onb-step" data-step="${step}" aria-labelledby="onbStepTitle">${onboardingStepHtml()}</div>
        <div id="onboardingErrorSlot">
          ${state.onboardingError ? `<div class="form-error" role="alert" id="onboardingError">${icon('alert', 16)}<span>${esc(state.onboardingError)}</span></div>` : ''}
        </div>
        <div class="onb-actions">
          ${step > 1
            ? `<button type="button" class="btn btn--ghost" data-action="onb-back">${icon('arrow-left', 16)}<span>${esc(t('onb.back'))}</span></button>`
            : '<span></span>'}
          <button type="submit" class="btn btn--primary btn--lg onb-next" ${state.onboardingSubmitting ? 'disabled aria-busy="true"' : ''}>
            ${state.onboardingSubmitting ? '<span class="spinner" aria-hidden="true"></span>' : ''}
            <span>${esc(state.onboardingSubmitting ? t('onb.starting') : step < 3 ? t('onb.next') : t('onb.start'))}</span>
            ${step < 3 ? icon('arrow-right', 16) : icon('spark', 16)}
          </button>
        </div>
      </form>
    </main>
    <footer class="onb-foot"><span>Qwark</span><span aria-hidden="true">·</span><span>${esc(t('app.tagline'))}</span></footer>
  </div>`;
  document.title = `${t('onb.title')} — Qwark`;
}

function clearOnboardingError() {
  state.onboardingError = '';
  const slot = document.getElementById('onboardingErrorSlot');
  if (slot) { slot.innerHTML = ''; slot.removeAttribute('data-has-error'); }
}

function handleOnboardingSubmit() {
  if (state.onboardingSubmitting) return;
  const step = state.onboardingStep;
  const d = state.onboardingDraft;
  if (step < 3) {
    state.onboardingError = '';
    state.onboardingStep = step + 1;
    renderApp();
    focusSoon('#onbStepTitle');
    return;
  }
  if (d.address === 'custom' && !d.address_custom.trim()) {
    state.onboardingError = t('onb.customRequired');
    renderApp();
    focusSoon('#onbCustom');
    return;
  }
  state.onboardingSubmitting = true;
  state.onboardingError = '';
  renderApp();
  (async () => {
    try {
      const boot = await api.completeOnboarding({
        mode: d.mode,
        language: d.language,
        user_name: d.user_name.trim(),
        address: d.address,
        address_custom: d.address_custom.trim(),
      });
      applyBootstrap(boot);
      state.onboardingSubmitting = false;
      state.onboardingDone = true;
      state.view = 'chat';
      state.panelOpen = false;
      state.historyOpen = false;
      state.messages = [];
      state.currentConversationId = null;
      state.draft = '';
      setRoute('#/chat', true);
      renderApp();
      showToast({ kind: 'success', message: t('onb.doneToast'), duration: 6500 });
      focusSoon('.mascot-dock');
      refreshExtrasInBackground();
    } catch (error) {
      state.onboardingSubmitting = false;
      state.onboardingError = friendlyError(error);
      renderApp();
    }
  })();
}

// ------------------------------------------------------------------ chat stage

function statusText() {
  switch (state.chatState) {
    case 'listening': return t('status.listening');
    case 'thinking': return t('status.thinking');
    case 'streaming': return t('status.streaming');
    case 'speaking': return t('status.speaking');
    default: return t('status.idle');
  }
}

function mascotVisualState() {
  if (state.chatState === 'thinking' || state.chatState === 'streaming') return 'thinking';
  if (state.chatState === 'speaking') return 'speaking';
  if (state.chatState === 'listening') return 'listening';
  return 'idle';
}

function renderChatStage() {
  const visual = mascotVisualState();
  const label = state.panelOpen ? statusText() : t('stage.hoverHint');
  const chips = CHIP_KEYS.map((key) => `<button type="button" class="chip" data-action="send-suggestion" data-text="${esc(t(key))}">${icon('spark', 14)}<span>${esc(t(key))}</span>${icon('arrow-right', 14, 'chip-arrow')}</button>`).join('');
  root.innerHTML = `<div class="stage chat-stage ${state.panelOpen ? 'is-panel-open' : ''}">
    <div class="ambient ambient--stage" aria-hidden="true"><span class="ambient-blob blob-a"></span><span class="ambient-blob blob-b"></span><span class="ambient-blob blob-c"></span><span class="ambient-grid"></span></div>
    <header class="stage-brand">
      <div class="brand-lockup">${brandMark('md')}<span class="brand-word">${esc(t('panel.title'))}</span></div>
      <span class="stage-badge">${icon('shield', 13)}<span>${esc(t('stage.badge'))}</span></span>
    </header>
    <section class="stage-invite" ${state.panelOpen ? 'aria-hidden="true"' : ''}>
      <span class="eyebrow">${icon('spark', 13)} ${esc(t('app.tagline'))}</span>
      <h1 class="invite-title">${esc(t('stage.invite.title'))}</h1>
      <p class="invite-body">${esc(t('stage.invite.body'))}</p>
      <div class="invite-cta-row">
        <button type="button" class="btn btn--primary btn--lg" data-action="open-panel">${icon('spark', 18)}<span>${esc(t('stage.invite.cta'))}</span></button>
        <span class="invite-hint"><kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>Q</kbd><span>${esc(t('stage.invite.hintKeyShort'))}</span></span>
      </div>
      <ul class="invite-features" role="list">
        <li>${icon('mic', 15)}<span>${esc(t('stage.invite.f1'))}</span></li>
        <li>${icon('timer', 15)}<span>${esc(t('stage.invite.f2'))}</span></li>
        <li>${icon('shield', 15)}<span>${esc(t('stage.invite.f3'))}</span></li>
      </ul>
    </section>
    <p class="stage-privacy">${icon('shield', 14)}<span>${esc(t('stage.privacy'))}</span></p>
    <button type="button" class="mascot-dock" data-action="toggle-panel" aria-expanded="${state.panelOpen}" aria-label="${esc(state.panelOpen ? t('stage.closeLabel') : t('stage.openLabel'))}" title="${esc(state.panelOpen ? t('panel.collapse') : t('stage.hoverHint'))}">
      <span class="mascot-label" id="mascotLabel">${esc(label)}</span>
      <span class="mascot-shelf" aria-hidden="true"></span>
      ${mascotSvg(visual, 'mascot--corner')}
    </button>
    ${state.panelOpen ? panelMarkup(chips) : ''}
  </div>`;
  if (state.panelOpen) {
    const input = document.getElementById('composerInput');
    if (input) {
      input.value = state.draft;
      autoGrow(input);
    }
    renderMessages({ scroll: true });
    updateComposer();
    updatePanelStatus();
  }
  document.title = state.onboardingDone ? `Qwark — ${statusText()}` : 'Qwark';
}

function panelMarkup(chips) {
  const tool = (action, iconName, labelKey) => `<button type="button" class="icon-btn icon-btn--ghost" data-action="${action}" aria-label="${esc(t(labelKey))}" title="${esc(t(labelKey))}">${icon(iconName, 18)}</button>`;
  return `<section class="panel" id="panel" role="region" aria-label="${esc(t('panel.aria'))}" tabindex="-1">
    <header class="panel-head">
      <div class="panel-id">
        ${brandMark('sm')}
        <div class="panel-id-text">
          <h2 class="panel-title">${esc(t('panel.title'))}</h2>
          <p class="panel-status"><span class="status-dot" id="panelStatusDot" data-state="${esc(state.chatState)}" aria-hidden="true"></span><span class="panel-status-text" id="panelStatus">${esc(statusText())}</span></p>
        </div>
      </div>
      <div class="panel-tools" role="toolbar" aria-label="${esc(t('panel.toolsLabel'))}">
        ${tool('new-chat', 'plus', 'panel.newChat')}
        ${tool('open-history', 'history', 'panel.history')}
        ${tool('open-settings', 'settings', 'panel.settings')}
        ${tool('close-panel', 'chevron-down', 'panel.collapse')}
      </div>
    </header>
    <div class="panel-body">
      <div class="messages" id="messages" role="log" aria-live="polite" aria-relevant="additions text" aria-label="${esc(t('panel.aria'))}"></div>
      ${composerMarkup(chips)}
    </div>
    ${state.historyOpen ? historyDrawerMarkup() : ''}
  </section>`;
}

function composerMarkup() {
  return `<div class="composer-dock">
    <div class="composer-editing" id="composerEditing" role="status" hidden>
      ${icon('pencil', 13)}<span class="composer-editing-label">${esc(t('chat.editing'))}</span>
      <button type="button" class="composer-editing-cancel" data-action="cancel-edit" aria-label="${esc(t('cancel'))}" title="${esc(t('cancel'))}">${icon('close', 13)}<span>${esc(t('cancel'))}</span></button>
    </div>
    <form class="composer" id="composerForm" novalidate>
      <button type="button" class="btn btn--secondary composer-mic" id="micBtn" data-action="toggle-mic" aria-label="${esc(t('chat.mic'))}" title="${esc(t('chat.mic'))}" aria-pressed="false">${icon('mic', 18)}</button>
      <label class="sr-only" for="composerInput">${esc(t('chat.inputLabel'))}</label>
      <textarea id="composerInput" class="composer-input" rows="1" maxlength="4000" placeholder="${esc(t('chat.placeholder'))}" autocomplete="off" spellcheck="true"></textarea>
      <button type="submit" class="btn btn--primary composer-send" id="sendBtn" aria-label="${esc(t('chat.send'))}" title="${esc(t('chat.send'))}">${icon('arrow-up', 18)}</button>
      <p class="sr-only" id="composerHint">${esc(t('chat.hint'))}</p>
    </form>
  </div>`;
}

function emptyStateHtml() {
  const chips = CHIP_KEYS.map((key) => `<button type="button" class="chip" data-action="send-suggestion" data-text="${esc(t(key))}">${icon('spark', 14)}<span>${esc(t(key))}</span>${icon('arrow-right', 14, 'chip-arrow')}</button>`).join('');
  return `<div class="chat-empty">
    <div class="chat-empty-art">${mascotSvg('idle', 'mascot--mini')}</div>
    <h3 class="chat-empty-title">${esc(t('chat.empty.title'))}</h3>
    <p class="chat-empty-body">${esc(t('chat.empty.body'))}</p>
    <div class="chip-list">${chips}</div>
  </div>`;
}

function skeletonMessagesHtml() {
  return `<div class="skeleton-stack" aria-hidden="true">
    <span class="skeleton skeleton--bubble skeleton--user"></span>
    <span class="skeleton skeleton--bubble skeleton--assistant"></span>
    <span class="skeleton skeleton--bubble skeleton--user skeleton--short"></span>
    <span class="skeleton skeleton--bubble skeleton--assistant"></span>
  </div><span class="sr-only">${esc(t('chat.loadingAria'))}</span>`;
}

function confirmWord() {
  return getLanguage() === 'ru' ? 'подтверждаю' : 'confirm';
}

function cancelWord() {
  return getLanguage() === 'ru' ? 'отмена' : 'cancel';
}

function messageHtml(message, index) {
  const meta = message.meta || {};
  const isUser = message.role === 'user';
  const isLast = index === state.messages.length - 1;
  const streaming = meta.streaming === true;
  const thinking = streaming && meta.thinking === true;
  const error = meta.error === true;
  const stopped = meta.stopped === true;
  const local = meta.local === true;
  const classes = ['msg', isUser ? 'msg--user' : 'msg--assistant'];
  if (error) classes.push('is-error');
  if (stopped) classes.push('is-stopped');
  if (local) classes.push('is-local');
  if (streaming) classes.push('is-streaming', thinking ? 'is-thinking' : 'has-text');
  const roleLabel = isUser ? t('chat.you') : t('chat.assistant');

  if (isUser) {
    const busy = state.chatState === 'thinking' || state.chatState === 'streaming' || state.chatState === 'listening';
    const editing = Boolean(state.editing && state.editing.messageId === message.id);
    // Only saved messages can be edited; a temp bubble is still waiting for its server id.
    const saved = !String(message.id).startsWith('temp-');
    const actions = [];
    if (saved && !busy) {
      actions.push(`<button type="button" class="msg-action ${editing ? 'is-active' : ''}" data-action="edit-message" data-message-id="${esc(message.id)}" aria-label="${esc(t('chat.edit'))}" title="${esc(t('chat.edit'))}">${icon('pencil', 13)}<span>${esc(t('chat.edit'))}</span></button>`);
    }
    actions.push(`<button type="button" class="msg-action" data-action="copy-message" data-message-id="${esc(message.id)}" aria-label="${esc(t('chat.copyMessage'))}" title="${esc(t('chat.copyMessage'))}">${icon('copy', 13)}<span>${esc(t('chat.copyMessage'))}</span></button>`);
    return `<article class="${classes.join(' ')}${editing ? ' is-editing' : ''}" data-message-id="${esc(message.id)}" aria-label="${esc(roleLabel)}">
      <div class="bubble"><div class="bubble-text">${esc(message.content)}</div></div>
      <div class="msg-footer"><div class="msg-notes"></div><div class="msg-actions">${actions.join('')}</div></div>
    </article>`;
  }

  if (streaming) {
    return `<article class="${classes.join(' ')}" data-message-id="${esc(message.id)}" data-temp="streaming" aria-label="${esc(roleLabel)}">
      <div class="bubble ${thinking ? '' : 'has-text'}">
        <span class="typing-dots" aria-hidden="true"><i></i><i></i><i></i></span>
        <span class="bubble-text">${esc(message.content || '')}</span>
        <span class="stream-caret" aria-hidden="true"></span>
      </div>
      <span class="sr-only" id="thinkingStatus">${thinking ? esc(t('chat.thinkingAria')) : ''}</span>
    </article>`;
  }

  const tag = error
    ? `<div class="bubble-tag">${icon('alert', 14)}<span>${esc(t('error'))}</span></div>`
    : '';
  const note = stopped
    ? `<span class="msg-note">${icon('stop', 12)}<span>${esc(t('chat.stopped'))}</span></span>`
    : '';
  const interruptedNote = meta.interrupted
    ? `<span class="msg-note msg-note--warn">${icon('alert', 12)}<span>${esc(t('chat.interrupted'))}</span></span>`
    : '';

  let confirmBox = '';
  if (isLast && meta.confirmation) {
    confirmBox = `<div class="confirm-box">
      <div class="confirm-note">${icon('shield', 14)}<span>${esc(t('chat.waitingConfirm'))} · ${esc(t('chat.confirmExpires'))}</span></div>
      <div class="confirm-actions">
        <button type="button" class="btn btn--primary btn--sm" data-action="confirm-pending" data-text="${esc(confirmWord())}">${icon('check', 15)}<span>${esc(t('chat.confirm'))}</span></button>
        <button type="button" class="btn btn--ghost btn--sm" data-action="confirm-pending" data-text="${esc(cancelWord())}"><span>${esc(t('chat.cancel'))}</span></button>
      </div>
    </div>`;
  }

  let footer = '';
  if (!local) {
    const canReplay = !error && message.content.trim().length > 0;
    const speaking = state.speakingMessageId === message.id && state.chatState === 'speaking';
    const actions = [];
    if (canReplay) {
      const label = speaking ? t('chat.stopSpeaking') : t('chat.replay');
      actions.push(`<button type="button" class="msg-action ${speaking ? 'is-active' : ''}" data-action="replay" data-message-id="${esc(message.id)}" aria-label="${esc(label)}" title="${esc(label)}">${icon(speaking ? 'stop' : 'play', 13)}<span>${esc(label)}</span></button>`);
    }
    actions.push(`<button type="button" class="msg-action" data-action="copy-message" data-message-id="${esc(message.id)}" aria-label="${esc(t('chat.copy'))}" title="${esc(t('chat.copy'))}">${icon('copy', 13)}<span>${esc(t('chat.copy'))}</span></button>`);
    footer = `<div class="msg-footer"><div class="msg-notes">${note}${interruptedNote}</div><div class="msg-actions">${actions.join('')}</div></div>`;
  } else if (note) {
    footer = `<div class="msg-footer"><div class="msg-notes">${note}</div></div>`;
  }

  return `<article class="${classes.join(' ')}" data-message-id="${esc(message.id)}" aria-label="${esc(roleLabel)}">
    <div class="bubble">${tag}<div class="bubble-text">${esc(message.content)}</div></div>
    ${confirmBox}
    ${footer}
  </article>`;
}

function renderMessages({ scroll = false } = {}) {
  const box = document.getElementById('messages');
  if (!box) return;
  if (state.messagesLoading) {
    box.innerHTML = skeletonMessagesHtml();
  } else if (!state.messages.length) {
    box.innerHTML = emptyStateHtml();
  } else {
    box.innerHTML = state.messages.map((message, index) => messageHtml(message, index)).join('');
  }
  if (scroll) {
    window.requestAnimationFrame(() => scrollMessages(false));
  }
}

function scrollMessages(smooth = false) {
  const box = document.getElementById('messages');
  if (!box) return;
  try {
    box.scrollTo({ top: box.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
  } catch {
    box.scrollTop = box.scrollHeight;
  }
}

function autoGrow(input) {
  if (!input) return;
  input.style.height = 'auto';
  const next = Math.min(input.scrollHeight, 400);
  input.style.height = `${next}px`;
  input.style.overflowY = input.scrollHeight > next ? 'auto' : 'hidden';
}

function updateComposer() {
  const generating = state.chatState === 'thinking' || state.chatState === 'streaming';
  const editing = Boolean(state.editing);
  const input = document.getElementById('composerInput');
  if (input) {
    input.placeholder = state.chatState === 'listening' ? t('chat.listeningPlaceholder') : t('chat.placeholder');
    input.setAttribute('aria-label', t('chat.inputLabel'));
  }
  const bar = document.getElementById('composerEditing');
  if (bar) bar.hidden = !editing;
  const send = document.getElementById('sendBtn');
  if (send) {
    send.innerHTML = generating ? icon('stop', 18) : icon('arrow-up', 18);
    send.classList.toggle('is-stop', generating);
    send.classList.toggle('is-edit-send', editing && !generating);
    const label = generating ? t('chat.stop') : editing ? t('chat.editSend') : t('chat.send');
    send.setAttribute('aria-label', label);
    send.title = label;
    send.disabled = !generating && (!state.draft.trim() || state.messagesLoading);
  }
  const mic = document.getElementById('micBtn');
  if (mic) {
    const listening = state.chatState === 'listening';
    const label = listening ? t('chat.micOn') : t('chat.mic');
    mic.classList.toggle('is-listening', listening);
    mic.setAttribute('aria-pressed', listening ? 'true' : 'false');
    mic.setAttribute('aria-label', label);
    mic.title = label;
    mic.disabled = generating || state.messagesLoading;
  }
  updatePanelStatus();
}

function updatePanelStatus() {
  const status = document.getElementById('panelStatus');
  if (status) status.textContent = statusText();
  const dot = document.getElementById('panelStatusDot');
  if (dot) dot.dataset.state = state.chatState;
  const label = document.getElementById('mascotLabel');
  if (label) label.textContent = state.panelOpen ? statusText() : t('stage.hoverHint');
  const visual = mascotVisualState();
  document.querySelectorAll('.mascot-dock .mascot').forEach((mascot) => {
    mascot.classList.remove('mascot--idle', 'mascot--listening', 'mascot--thinking', 'mascot--speaking');
    mascot.classList.add(`mascot--${visual}`);
    mascot.dataset.state = visual;
  });
}

function clearCollapseTimer() {
  if (collapseTimer) {
    window.clearTimeout(collapseTimer);
    collapseTimer = null;
  }
}

function scheduleCollapse() {
  clearCollapseTimer();
  const seconds = Number(state.settings['ui.collapse_timer'] || 0);
  if (!seconds) return;
  collapseTimer = window.setTimeout(() => {
    if (state.panelOpen && state.view === 'chat' && !state.historyOpen && !state.confirm
        && state.chatState === 'idle' && !state.draft.trim()) {
      closePanel();
    }
  }, seconds * 1000);
}

// ----------------------------------------------------------------- history UI

function historyBodyHtml() {
  if (state.historyLoading) {
    return `<div class="skeleton-stack" aria-hidden="true"><span class="skeleton skeleton--row"></span><span class="skeleton skeleton--row"></span><span class="skeleton skeleton--row"></span></div><span class="sr-only">${esc(t('history.loading'))}</span>`;
  }
  if (state.historyError) {
    return `<div class="drawer-empty"><span class="drawer-empty-icon">${icon('alert', 26)}</span><p>${esc(state.historyError)}</p><button type="button" class="btn btn--secondary btn--sm" data-action="open-history">${icon('refresh', 15)}<span>${esc(t('refresh'))}</span></button></div>`;
  }
  if (!state.conversations.length) {
    return `<div class="drawer-empty">
      <span class="drawer-empty-icon">${icon('history', 28)}</span>
      <h3>${esc(t('history.empty.title'))}</h3>
      <p>${esc(t('history.empty.body'))}</p>
      <button type="button" class="btn btn--primary btn--sm" data-action="new-chat">${icon('plus', 15)}<span>${esc(t('history.start'))}</span></button>
    </div>`;
  }
  return `<ul class="history-list" role="list">
    ${state.conversations.map((conversation) => {
      const active = conversation.id === state.currentConversationId;
      const title = conversation.title || t('history.untitled');
      return `<li class="history-row ${active ? 'is-current' : ''}">
        <button type="button" class="history-open" data-action="load-conversation" data-id="${esc(conversation.id)}">
          <span class="history-title">${esc(title)}</span>
          <span class="history-meta">${esc(formatRelativeDate(conversation.updated_at))}${active ? ` · ${esc(t('history.current'))}` : ''}</span>
        </button>
        <button type="button" class="icon-btn icon-btn--ghost history-delete" data-action="ask-delete-conversation" data-id="${esc(conversation.id)}" data-title="${esc(title)}" aria-label="${esc(t('history.delete'))}: ${esc(title)}" title="${esc(t('history.delete'))}">${icon('trash', 16)}</button>
      </li>`;
    }).join('')}
  </ul>`;
}

function historyDrawerMarkup() {
  return `<div class="drawer-layer" id="historyDrawer">
    <div class="drawer-scrim" data-action="close-history"></div>
    <section class="drawer" role="dialog" aria-modal="true" aria-labelledby="historyTitle" tabindex="-1">
      <header class="drawer-head">
        <div><h2 id="historyTitle" tabindex="-1">${esc(t('history.title'))}</h2><p class="drawer-sub">${esc(t('history.count', { n: state.conversations.length }))}</p></div>
        <button type="button" class="icon-btn icon-btn--ghost" data-action="close-history" aria-label="${esc(t('history.close'))}" title="${esc(t('history.close'))}">${icon('close', 18)}</button>
      </header>
      <div class="drawer-body" id="historyBody">${historyBodyHtml()}</div>
      <footer class="drawer-foot">${icon('shield', 14)}<span>${esc(t('history.footer'))}</span></footer>
    </section>
  </div>`;
}

function updateHistoryDrawer() {
  const layer = document.getElementById('historyDrawer');
  if (!layer) return;
  const wrapper = document.createElement('div');
  wrapper.innerHTML = historyDrawerMarkup();
  layer.replaceWith(wrapper.firstElementChild);
}

// -------------------------------------------------------------------- settings

function renderSettings() {
  const section = sectionById(state.settingsSection);
  const query = state.settingsQuery || '';
  root.innerHTML = `<div class="settings-layer" role="dialog" aria-modal="true" aria-labelledby="settingsHeading">
    <div class="ambient ambient--settings" aria-hidden="true"><span class="ambient-blob blob-b"></span><span class="ambient-blob blob-c"></span></div>
    <div class="settings-window ${isDesktop ? 'has-desk-bar' : ''}">
      ${isDesktop ? deskTitlebar('desk.settings', { closeAction: 'win-close-settings', closeLabelKey: 'close' }) : ''}
      <aside class="settings-sidebar">
        <div class="sidebar-brand">
          <div class="brand-lockup">${brandMark('md')}<div class="sidebar-brand-text"><span class="brand-word">${esc(t('panel.title'))}</span><span class="sidebar-brand-sub">${esc(t('settings.title'))}</span></div></div>
        </div>
        <nav class="settings-nav" aria-label="${esc(t('settings.navLabel'))}">
          ${SECTIONS.map((s) => `<button type="button" class="nav-item ${s.id === section.id ? 'is-active' : ''}" data-action="settings-section" data-section="${s.id}" ${s.id === section.id ? 'aria-current="page"' : ''}>${icon(s.icon, 18)}<span>${esc(t(s.titleKey))}</span></button>`).join('')}
        </nav>
        <div class="sidebar-foot">
          <span class="local-pill">${icon('shield', 15)}<span>${esc(t('settings.localBadge'))}</span></span>
          <span class="sidebar-version">Qwark ${esc(state.info.version || state.boot?.version || '0.1.0')} · Rust</span>
        </div>
      </aside>
      <section class="settings-main" aria-label="${esc(t(section.titleKey))}">
        <header class="settings-topbar">
          <div class="search-field">
            <span class="search-icon" aria-hidden="true">${icon('search', 18)}</span>
            <label class="sr-only" for="settingsSearch">${esc(t('settings.searchLabel'))}</label>
            <input id="settingsSearch" class="search-input" type="search" placeholder="${esc(t('settings.search'))}" value="${esc(query)}" autocomplete="off" spellcheck="false">
            <button type="button" class="search-clear" id="searchClear" data-action="settings-search-clear" aria-label="${esc(t('settings.clearSearch'))}" title="${esc(t('settings.clearSearch'))}" ${query.trim() ? '' : 'hidden'}>${icon('close', 15)}</button>
          </div>
          <button type="button" class="icon-btn icon-btn--ghost settings-close" data-action="settings-close" aria-label="${esc(t('settings.close'))}" title="${esc(t('settings.close'))}">${icon('close', 20)}</button>
        </header>
        <div class="settings-content" id="settingsContent" tabindex="-1">${settingsContentHtml()}</div>
      </section>
    </div>
  </div>`;
  document.title = `${t(section.titleKey)} — Qwark`;
}

function settingsContentHtml() {
  const ctx = { settings: state.settings, voices: state.voices || [] };
  const query = (state.settingsQuery || '').trim();
  if (query) {
    const needle = query.toLowerCase();
    let total = 0;
    const groups = [];
    for (const section of SECTIONS) {
      const matches = [];
      for (const group of section.groups) {
        for (const item of group.items) {
          if (!isItemVisible(item, state.settings)) continue;
          if (itemSearchText(item, section, ctx).toLowerCase().includes(needle)) matches.push(item);
        }
      }
      if (matches.length) {
        total += matches.length;
        groups.push(`<section class="search-group" aria-labelledby="search-${section.id}">
          <h2 class="search-group-title" id="search-${section.id}">${icon(section.icon, 16)}<span>${esc(t(section.titleKey))}</span></h2>
          <div class="settings-group">${renderItemSequence(matches, ctx)}</div>
        </section>`);
      }
    }
    if (!total) {
      return `<div class="search-empty">
        <span class="search-empty-icon">${icon('search', 28)}</span>
        <h2>${esc(t('settings.nothing'))}</h2>
        <p>${esc(t('settings.nothingHint'))}</p>
        <button type="button" class="btn btn--secondary" data-action="settings-search-clear">${esc(t('settings.clearSearch'))}</button>
      </div>`;
    }
    return `<div class="search-summary" role="status">${icon('search', 16)}<span>${esc(t('settings.resultsCount', { n: total }))}</span></div>${groups.join('')}`;
  }

  const section = sectionById(state.settingsSection);
  let body = '';
  for (const group of section.groups) {
    const items = group.items.filter((item) => isItemVisible(item, state.settings));
    if (!items.length) continue;
    if (items.some((item) => item.type === 'custom')) {
      body += `<div class="settings-group custom-group">${items.map((item) => item.type === 'custom' ? renderCustomItem(item) : '').join('')}</div>`;
      continue;
    }
    body += `<section class="settings-group">
      ${group.titleKey ? `<h2 class="group-title">${esc(t(group.titleKey))}</h2>` : ''}
      <div class="card">${items.map((item) => renderStandardRow(item, ctx)).join('')}</div>
    </section>`;
  }
  return `<div class="section-intro">
      <span class="section-icon">${icon(section.icon, 22)}</span>
      <div><h1 class="section-title" id="settingsHeading" tabindex="-1">${esc(t(section.titleKey))}</h1><p class="section-desc">${esc(t(section.descKey))}</p></div>
    </div>
    <div class="settings-groups">${body}</div>`;
}

function renderItemSequence(items, ctx) {
  let html = '';
  let buffer = [];
  const flush = () => {
    if (buffer.length) {
      html += `<div class="card">${buffer.map((item) => renderStandardRow(item, ctx)).join('')}</div>`;
      buffer = [];
    }
  };
  for (const item of items) {
    if (item.type === 'custom') {
      flush();
      html += renderCustomItem(item);
    } else {
      buffer.push(item);
    }
  }
  flush();
  return html;
}

function renderStandardRow(item, ctx) {
  const s = state.settings;
  if (item.type === 'info') {
    return `<div class="row row--info">
      <div class="row-meta"><div class="row-label">${esc(t(item.labelKey))}</div><p class="row-body">${esc(t(item.bodyKey))}</p></div>
    </div>`;
  }
  const key = item.key;
  const id = `set-${key}`;
  const label = t(item.labelKey);
  const hint = item.hintKey ? `<p class="row-hint" id="hint-${esc(key)}">${esc(t(item.hintKey))}</p>` : '';
  const described = item.hintKey ? ` aria-describedby="hint-${esc(key)}"` : '';
  const val = s[key];

  if (item.type === 'text') {
    const placeholder = item.placeholderKey ? t(item.placeholderKey) : '';
    return `<div class="row row--field">
      <div class="row-meta"><label class="row-label" for="${esc(id)}">${esc(label)}</label>${hint}</div>
      <div class="row-control row-control--field"><input class="input" id="${esc(id)}" data-setting-key="${esc(key)}" type="text" value="${esc(val ?? '')}" ${item.maxlength ? `maxlength="${item.maxlength}"` : ''} placeholder="${esc(placeholder)}" autocomplete="${esc(item.autocomplete || 'off')}" spellcheck="false"${described}></div>
    </div>`;
  }

  if (item.type === 'textarea') {
    const placeholder = item.placeholderKey ? t(item.placeholderKey) : '';
    return `<div class="row row--stacked">
      <div class="row-meta"><label class="row-label" for="${esc(id)}">${esc(label)}</label>${hint}</div>
      <textarea class="input textarea" id="${esc(id)}" data-setting-key="${esc(key)}" rows="${item.rows || 4}" ${item.maxlength ? `maxlength="${item.maxlength}"` : ''} placeholder="${esc(placeholder)}"${described} spellcheck="true">${esc(val ?? '')}</textarea>
    </div>`;
  }

  if (item.type === 'select') {
    const options = getOptions(item, ctx);
    const numeric = options.some((option) => typeof option.value === 'number');
    return `<div class="row row--field">
      <div class="row-meta"><label class="row-label" for="${esc(id)}">${esc(label)}</label>${hint}</div>
      <div class="row-control">
        <div class="select-wrap">
          <select class="select" id="${esc(id)}" data-setting-key="${esc(key)}" ${numeric ? 'data-value-type="number"' : ''}${described}>
            ${options.map((option) => `<option value="${esc(option.value)}" ${String(option.value) === String(val) ? 'selected' : ''}>${esc(option.label)}</option>`).join('')}
          </select>
          ${icon('chevron-down', 16, 'select-chevron')}
        </div>
      </div>
    </div>`;
  }

  if (item.type === 'toggle') {
    const on = val === true;
    return `<div class="row row--field">
      <div class="row-meta"><span class="row-label" id="lbl-${esc(key)}">${esc(label)}</span>${hint}</div>
      <div class="row-control row-control--switch">
        <button type="button" class="switch ${on ? 'is-on' : ''}" role="switch" aria-checked="${on ? 'true' : 'false'}" aria-labelledby="lbl-${esc(key)}" data-action="toggle-setting" data-key="${esc(key)}"><span class="switch-thumb"></span></button>
      </div>
    </div>`;
  }

  if (item.type === 'range') {
    const value = Number(val ?? item.min ?? 0);
    const min = item.min ?? 0;
    const max = item.max ?? 100;
    const step = item.step ?? 1;
    const pct = max > min ? ((value - min) / (max - min)) * 100 : 0;
    const unit = item.unit || '';
    return `<div class="row row--field">
      <div class="row-meta"><label class="row-label" for="${esc(id)}">${esc(label)}</label>${hint}</div>
      <div class="row-control row-control--range">
        <input type="range" class="range" id="${esc(id)}" data-setting-key="${esc(key)}" data-unit="${esc(unit)}" min="${min}" max="${max}" step="${step}" value="${value}" style="--range-progress:${pct}%"${described}>
        <output class="range-value" id="out-${esc(key)}" for="${esc(id)}">${esc(value)}${esc(unit)}</output>
      </div>
    </div>`;
  }
  return '';
}

function renderCustomItem(item) {
  switch (item.id) {
    case 'keys': return renderKeysCustom();
    case 'autostart': return renderAutostartCustom();
    case 'voices': return renderVoicesCustom();
    case 'account': return renderAccountCustom();
    case 'github': return renderGithubCustom();
    case 'mail': return renderMailCustom();
    case 'schedules': return renderSchedulesCustom();
    case 'memory': return renderMemoryCustom();
    case 'about': return renderAboutCustom();
    default: return '';
  }
}

function skeletonRows(count = 2) {
  return `<div class="skeleton-stack" aria-hidden="true">${Array.from({ length: count }, () => '<span class="skeleton skeleton--row"></span>').join('')}</div>`;
}

function resultHtml(result) {
  if (!result) return '';
  if (result.loading) {
    return `<span class="pill pill--neutral"><span class="spinner" aria-hidden="true"></span><span>${esc(t('testing'))}</span></span>`;
  }
  if (result.ok) {
    return `<span class="pill pill--ok">${icon('check', 14)}<span>${esc(t('models.testOk'))}</span></span>`;
  }
  const text = result.raw ? result.message : `${t('models.testFailed')}: ${result.message}`;
  return `<span class="pill pill--error">${icon('alert', 14)}<span>${esc(text)}</span></span>`;
}

function renderKeysCustom() {
  const overview = state.secretsOverview;
  if (!overview) {
    return `<div class="custom-block"><div class="card">${skeletonRows(3)}</div></div>`;
  }
  const configured = Boolean(overview.configured);
  const saved = overview.key;
  const result = state.keyResults.key;
  const resultLocal = state.keyResults.local;
  const cloudHtml = `<section class="key-card" data-key-card="api">
    <div class="key-card-head">
      <div class="key-id">
        <span class="key-logo">${icon('key', 18)}</span>
        <div><h3 class="key-name">${esc(t('models.key.title'))}</h3><p class="key-model">${esc(t('models.key.subtitle'))}</p></div>
      </div>
      <span class="pill ${configured ? 'pill--ok' : 'pill--neutral'}"><span class="pill-dot" aria-hidden="true"></span><span>${esc(configured ? t('models.saved') : t('models.notSet'))}</span></span>
    </div>
    ${configured && saved ? `<div class="key-masks" aria-label="${esc(t('models.saved'))}"><code class="key-mask">${esc(saved.mask)}</code></div>` : ''}
    <div class="key-form">
      <label class="sr-only" for="key-input-key">${esc(t('models.key.label'))}</label>
      <input class="input" id="key-input-key" type="password" data-key-input="key" placeholder="${esc(t('models.key.placeholder'))}" autocomplete="off" spellcheck="false">
      <div class="key-actions">
        <button type="button" class="btn btn--primary btn--sm" data-action="key-save">${icon('plus', 15)}<span>${esc(t('models.key.save'))}</span></button>
        <button type="button" class="btn btn--secondary btn--sm" data-action="key-test" data-resource="key" ${configured ? '' : 'disabled'}>${icon('bolt', 15)}<span>${esc(t('models.key.test'))}</span></button>
        <button type="button" class="btn btn--ghost btn--sm key-remove" data-action="key-remove" ${configured ? '' : 'disabled'}>${icon('trash', 15)}<span>${esc(t('models.key.remove'))}</span></button>
      </div>
    </div>
    <p class="inline-result" id="key-result-key" role="status" aria-live="polite">${resultHtml(result)}</p>
  </section>`;
  const localModel = overview.local_model || '—';
  const localHtml = `<section class="key-card key-card--local" data-key-card="local">
    <div class="key-card-head">
      <div class="key-id">
        <span class="key-logo key-logo--accent">${icon('bolt', 18)}</span>
        <div><h3 class="key-name">${esc(t('models.local.title'))}</h3><p class="key-model">${esc(localModel)}</p></div>
      </div>
      <span class="pill pill--accent"><span class="pill-dot" aria-hidden="true"></span><span>${esc(t('models.local.badge'))}</span></span>
    </div>
    <p class="key-note">${esc(t('models.local.body', { url: overview.local_url || '—', model: localModel }))}</p>
    <div class="key-actions">
      <button type="button" class="btn btn--secondary btn--sm" data-action="key-test" data-resource="local">${icon('bolt', 15)}<span>${esc(t('models.local.test'))}</span></button>
    </div>
    <p class="inline-result" id="key-result-local" role="status" aria-live="polite">${resultHtml(resultLocal)}</p>
  </section>`;
  return `<div class="custom-block">
    <div class="custom-head"><h2 class="group-title">${esc(t('models.keys.title'))}</h2><p class="group-hint">${esc(t('models.keys.hint'))}</p></div>
    <div class="key-list">${cloudHtml}</div>
    <div class="key-list key-list--single">${localHtml}</div>
    <div class="note-card"><span class="note-icon">${icon('shield', 18)}</span><div><h3>${esc(t('models.security.title'))}</h3><p>${esc(t('models.security.body', { backend: overview.backend || state.info.secret_backend || '—' }))}</p></div></div>
  </div>`;
}

function renderGithubCustom() {
  const info = state.githubInfo;
  if (!info) {
    return `<div class="custom-block"><div class="card">${skeletonRows(2)}</div></div>`;
  }
  const connected = Boolean(info.connected);
  const login = state.githubLogin;
  const busy = state.githubBusy;
  const pill = connected
    ? `<span class="pill pill--ok"><span class="pill-dot" aria-hidden="true"></span><span>${esc(login ? t('github.connectedAs', { login }) : t('github.connected', { last4: info.token_last4 || '••••' }))}</span></span>`
    : `<span class="pill pill--neutral"><span class="pill-dot" aria-hidden="true"></span><span>${esc(t('github.notConnected'))}</span></span>`;
  return `<div class="custom-block">
    <section class="integration-card">
      <div class="integration-head">
        <div class="integration-id">
          <span class="key-logo">${icon('code', 18)}</span>
          <div><h2 class="integration-title">${esc(t('github.title'))}</h2><p class="integration-desc">${esc(t('github.body'))}</p></div>
        </div>
        ${pill}
      </div>
      <div class="integration-fields">
        <div class="field-block">
          <label class="field-label" for="githubToken">${esc(t('github.tokenLabel'))}</label>
          <div class="field-inline">
            <input class="input" id="githubToken" type="password" placeholder="${esc(t('github.tokenPlaceholder'))}" autocomplete="off" spellcheck="false">
            <button type="button" class="btn btn--primary btn--sm" data-action="github-save-token">${icon('key', 15)}<span>${esc(t('github.saveToken'))}</span></button>
          </div>
        </div>
        <div class="field-block">
          <label class="field-label" for="githubRepo">${esc(t('github.repoLabel'))}</label>
          <div class="field-inline">
            <input class="input" id="githubRepo" type="text" value="${esc(info.default_repo || '')}" placeholder="${esc(t('github.repoPlaceholder'))}" autocomplete="off" spellcheck="false">
            <button type="button" class="btn btn--secondary btn--sm" data-action="github-save-repo" ${busy === 'repo' ? 'disabled aria-busy="true"' : ''}>${busy === 'repo' ? '<span class="spinner" aria-hidden="true"></span>' : icon('check', 15)}<span>${esc(t('github.saveRepo'))}</span></button>
          </div>
          <p class="field-hint">${esc(t('github.repoHint'))}</p>
        </div>
      </div>
      <div class="integration-actions">
        <button type="button" class="btn btn--secondary btn--sm" data-action="github-test" ${connected && busy !== 'test' ? '' : 'disabled'} ${busy === 'test' ? 'aria-busy="true"' : ''}>${busy === 'test' ? '<span class="spinner" aria-hidden="true"></span>' : icon('bolt', 15)}<span>${esc(busy === 'test' ? t('github.testing') : t('github.test'))}</span></button>
        <button type="button" class="btn btn--ghost btn--sm key-remove" data-action="github-remove" ${connected ? '' : 'disabled'}>${icon('trash', 15)}<span>${esc(t('github.remove'))}</span></button>
      </div>
      <p class="inline-result" id="github-result" role="status" aria-live="polite">${resultHtml(state.githubResult)}</p>
    </section>
    <div class="note-card"><span class="note-icon">${icon('shield', 18)}</span><div><h3>${esc(t('models.security.title'))}</h3><p>${esc(t('github.security', { backend: state.info.secret_backend || '—' }))}</p></div></div>
  </div>`;
}

function renderMailCustom() {
  return `<div class="custom-block">
    <section class="unavailable-card">
      <div class="unavailable-head">
        <span class="key-logo key-logo--muted">${icon('mail', 18)}</span>
        <h2 class="integration-title">${esc(t('mail.title'))}</h2>
        <span class="pill pill--warning">${esc(t('mail.badge'))}</span>
      </div>
      <p class="unavailable-body">${esc(t('mail.body'))}</p>
    </section>
  </div>`;
}

function renderVoicesCustom() {
  const current = state.settings['speech.voice'];
  const profile = (state.voices || []).find((voice) => voice.id === current);
  const currentLabel = profile ? `${profile.name} · ${langName(profile.language)}` : '—';
  const groups = LANGUAGES.map((lang) => {
    const list = (state.voices || []).filter((voice) => voice.language === lang.code);
    return `<section class="voice-group" aria-labelledby="voice-lang-${lang.code}">
      <h3 class="voice-lang" id="voice-lang-${lang.code}">${esc(lang.native)}<span class="voice-code">${lang.code.toUpperCase()}</span></h3>
      <div class="voice-options">
        ${list.map((voice) => {
          const selected = voice.id === current;
          return `<button type="button" class="voice-option ${selected ? 'is-selected' : ''}" data-action="voice-select" data-voice="${esc(voice.id)}" aria-pressed="${selected ? 'true' : 'false'}" aria-label="${esc(t('voices.choose', { name: voice.name }))}">
            <span class="voice-icon">${icon('headphones', 17)}</span>
            <span class="voice-name">${esc(voice.name)}</span>
            ${selected ? `<span class="voice-check">${icon('check', 15)}<span class="sr-only">${esc(t('voices.selected'))}</span></span>` : ''}
          </button>`;
        }).join('')}
      </div>
    </section>`;
  }).join('');
  return `<div class="custom-block">
    <section class="voice-current">
      <span class="voice-current-icon">${icon('volume', 20)}</span>
      <div><span class="eyebrow">${esc(t('voices.current'))}</span><strong>${esc(currentLabel)}</strong></div>
    </section>
    <div class="custom-head"><h2 class="group-title">${esc(t('voices.builtin.title'))}</h2><p class="group-hint">${esc(t('voices.builtin.hint'))}</p></div>
    <div class="voice-grid">${groups}</div>
    <div class="note-card"><span class="note-icon">${icon('info', 18)}</span><div><h3>${esc(t('voices.custom.title'))}</h3><p>${esc(t('voices.custom.body'))}</p></div></div>
  </div>`;
}

function renderAccountCustom() {
  const mode = state.settings['onboarding.mode'] === 'keys' ? t('account.mode.keys') : t('account.mode.local');
  const deviceId = state.settings['device.id'] || '—';
  return `<div class="custom-block">
    <section class="integration-card account-card">
      <div class="integration-head">
        <div class="integration-id">
          <span class="key-logo">${icon('user', 18)}</span>
          <div><h2 class="integration-title">${esc(t('account.local.title'))}</h2><p class="integration-desc">${esc(t('account.local.body'))}</p></div>
        </div>
        <span class="pill pill--accent"><span class="pill-dot" aria-hidden="true"></span><span>${esc(t('account.status.only'))}</span></span>
      </div>
      <dl class="info-list">
        <div><dt>${esc(t('account.deviceId'))}</dt><dd><code>${esc(deviceId)}</code></dd></div>
        <div><dt>${esc(t('account.mode'))}</dt><dd>${esc(mode)}</dd></div>
        <div><dt>${esc(t('about.secrets'))}</dt><dd>${esc(state.info.secret_backend || '—')}</dd></div>
      </dl>
    </section>
    <section class="unavailable-card">
      <div class="unavailable-head">
        <span class="key-logo key-logo--muted">${icon('cloud-off', 18)}</span>
        <h2 class="integration-title">${esc(t('account.cloud.title'))}</h2>
        <span class="pill pill--warning">${esc(t('account.cloud.badge'))}</span>
      </div>
      <p class="unavailable-body">${esc(t('account.cloud.body'))}</p>
    </section>
  </div>`;
}

function scheduleTitle(schedule) {
  const kind = t(`auto.kind.${schedule.kind}`);
  const label = schedule.label || t(`auto.kind.${schedule.kind}`);
  if (schedule.kind === 'reminder') return `${kind}: ${label}`;
  return `${kind} · ${label}`;
}

function renderSchedulesCustom() {
  const rows = state.schedules || [];
  const listHtml = rows.length
    ? `<ul class="schedule-list" role="list">
        ${rows.map((schedule) => {
          const recurrence = t(`auto.rec.${schedule.recurrence}`);
          const iconName = schedule.kind === 'timer' ? 'timer' : schedule.kind === 'alarm' ? 'bell' : 'message';
          const deleteLabel = t('auto.schedules.delete', { label: schedule.label });
          return `<li class="schedule-row">
            <span class="schedule-icon">${icon(iconName, 18)}</span>
            <div class="schedule-main">
              <div class="schedule-title">${esc(scheduleTitle(schedule))}</div>
              <div class="schedule-meta"><span>${esc(formatScheduleWhen(schedule.due_at))}</span>${schedule.recurrence !== 'once' ? `<span class="pill pill--neutral">${esc(recurrence)}</span>` : ''}</div>
            </div>
            <button type="button" class="icon-btn icon-btn--ghost" data-action="schedule-delete" data-id="${esc(schedule.id)}" aria-label="${esc(deleteLabel)}" title="${esc(deleteLabel)}">${icon('trash', 16)}</button>
          </li>`;
        }).join('')}
      </ul>`
    : `<div class="empty-inline">${icon('timer', 22)}<p>${esc(t('auto.schedules.empty'))}</p></div>`;
  return `<div class="custom-block">
    <div class="custom-head"><h2 class="group-title">${esc(t('auto.schedules.title'))}</h2><p class="group-hint">${esc(t('auto.schedules.hint'))}</p></div>
    <div class="card card--flush">${state.schedulesLoading ? skeletonRows(2) : listHtml}</div>
  </div>`;
}

function renderAutostartCustom() {
  const info = state.autostart;
  if (!info) {
    return `<div class="custom-block"><div class="card">${skeletonRows(1)}</div></div>`;
  }
  const supported = Boolean(info.supported);
  const enabled = Boolean(info.enabled);
  const busy = state.autostartBusy;
  const note = !supported ? t('autostart.unsupported') : (info.error ? t('autostart.readError') : '');
  const pathLine = supported && info.path ? `<p class="row-hint">${esc(t('autostart.path', { path: info.path }))}</p>` : '';
  return `<div class="custom-block">
    <div class="custom-head"><h2 class="group-title">${esc(t('autostart.title'))}</h2><p class="group-hint">${esc(t('autostart.hint'))}</p></div>
    <div class="card">
      <div class="row row--field">
        <div class="row-meta">
          <span class="row-label" id="lbl-autostart">${esc(t('autostart.label'))}</span>
          <p class="row-hint" id="hint-autostart">${esc(enabled ? t('autostart.on') : t('autostart.off'))}</p>
          ${note ? `<p class="row-hint">${icon('alert', 13)} ${esc(note)}</p>` : ''}
          ${pathLine}
        </div>
        <div class="row-control row-control--switch">
          <button type="button" class="switch ${enabled ? 'is-on' : ''}" role="switch" aria-checked="${enabled ? 'true' : 'false'}" aria-labelledby="lbl-autostart" aria-describedby="hint-autostart" data-action="toggle-autostart" ${supported && !busy ? '' : 'disabled'}${busy ? ' aria-busy="true"' : ''}><span class="switch-thumb"></span></button>
        </div>
      </div>
    </div>
  </div>`;
}

function renderMemoryCustom() {
  const rows = state.memories || [];
  const listHtml = rows.length
    ? `<ul class="memory-list" role="list">
        ${rows.map((memory) => `<li class="memory-row">
          <span class="memory-spark" aria-hidden="true">${icon('spark', 15)}</span>
          <p class="memory-text">${esc(memory.content)}</p>
          <button type="button" class="icon-btn icon-btn--ghost" data-action="memory-delete" data-id="${esc(memory.id)}" aria-label="${esc(t('memory.delete', { content: clampText(memory.content, 40) }))}" title="${esc(t('delete'))}">${icon('trash', 16)}</button>
        </li>`).join('')}
      </ul>`
    : `<div class="empty-inline">${icon('memory', 22)}<p>${esc(t('memory.empty'))}</p></div>`;
  return `<div class="custom-block">
    <div class="custom-head">
      <div class="head-row"><h2 class="group-title">${esc(t('memory.title'))}</h2><span class="pill pill--neutral">${esc(t('memory.count', { n: rows.length }))}</span></div>
      <p class="group-hint">${esc(t('memory.hint'))}</p>
    </div>
    <div class="card card--flush">
      <form class="memory-add" id="memoryAddForm" data-form="memory-add" novalidate>
        <label class="sr-only" for="memoryInput">${esc(t('memory.addLabel'))}</label>
        <input class="input" id="memoryInput" type="text" maxlength="400" placeholder="${esc(t('memory.addPlaceholder'))}" autocomplete="off">
        <button type="submit" class="btn btn--primary btn--sm">${icon('plus', 15)}<span>${esc(t('memory.add'))}</span></button>
      </form>
      ${state.memoriesLoading ? skeletonRows(2) : listHtml}
    </div>
    <div class="custom-head custom-head--spaced"><h2 class="group-title">${esc(t('memory.data.title'))}</h2></div>
    <div class="data-grid">
      <section class="data-card">
        <span class="key-logo">${icon('download', 18)}</span>
        <div class="data-text"><h3>${esc(t('memory.export'))}</h3><p>${esc(t('memory.exportHint'))}</p></div>
        <button type="button" class="btn btn--secondary btn--sm" data-action="export-data" ${state.exporting ? 'disabled aria-busy="true"' : ''}>${state.exporting ? '<span class="spinner" aria-hidden="true"></span>' : icon('download', 15)}<span>${esc(t('memory.export'))}</span></button>
      </section>
      <section class="data-card data-card--danger">
        <span class="key-logo key-logo--danger">${icon('trash', 18)}</span>
        <div class="data-text"><h3>${esc(t('memory.clear'))}</h3><p>${esc(t('memory.clearHint'))}</p></div>
        <button type="button" class="btn btn--ghost btn--sm key-remove" data-action="clear-history-request">${icon('trash', 15)}<span>${esc(t('memory.clear'))}</span></button>
      </section>
    </div>
  </div>`;
}

function renderAboutCustom() {
  const info = state.info || {};
  const platform = info.platform === 'windows' ? 'Windows' : info.platform === 'macos' ? 'macOS' : (info.platform || '—');
  const platformLine = t('about.platformValue', { os: platform });
  const localModel = state.secretsOverview ? `${state.secretsOverview.local_model || '—'} · ${state.secretsOverview.local_url || '—'}` : '—';
  const code = (value) => `<code>${esc(value || '—')}</code>`;
  return `<div class="custom-block">
    <section class="integration-card about-card">
      <div class="integration-head">
        <div class="integration-id">
          <span class="key-logo">${icon('spark', 18)}</span>
          <div><h2 class="integration-title">Qwark ${esc(info.version || state.boot?.version || '')}</h2><p class="integration-desc">${esc(platformLine)}</p></div>
        </div>
        <span class="pill pill--accent"><span class="pill-dot" aria-hidden="true"></span><span>Rust</span></span>
      </div>
      <dl class="info-list">
        <div><dt>${esc(t('about.version'))}</dt><dd>${esc(info.version || '—')}</dd></div>
        <div><dt>${esc(t('about.platform'))}</dt><dd>${esc(platformLine)}</dd></div>
        <div><dt>${esc(t('about.dataDir'))}</dt><dd>${code(info.data_dir)}</dd></div>
        <div><dt>${esc(t('about.database'))}</dt><dd>${code(info.db_path)}</dd></div>
        <div><dt>${esc(t('about.secrets'))}</dt><dd>${esc(info.secret_backend || '—')}</dd></div>
        <div><dt>${esc(t('about.localModel'))}</dt><dd>${code(localModel)}</dd></div>
      </dl>
    </section>
    <div class="note-card"><span class="note-icon">${icon('info', 18)}</span><div><h3>${esc(t('about.diagnostics'))}</h3><p>${esc(t('about.diagBody'))}</p></div></div>
    <div class="data-grid">
      <section class="data-card">
        <span class="key-logo">${icon('refresh', 18)}</span>
        <div class="data-text"><h3>${esc(t('about.onboarding'))}</h3><p>${esc(t('about.onboardingHint'))}</p></div>
        <button type="button" class="btn btn--secondary btn--sm" data-action="replay-onboarding">${icon('refresh', 15)}<span>${esc(t('about.onboarding'))}</span></button>
      </section>
      <section class="data-card">
        <span class="key-logo">${icon('palette', 18)}</span>
        <div class="data-text"><h3>${esc(t('about.design'))}</h3><p>${esc(t('about.designHint'))}</p></div>
        <button type="button" class="btn btn--ghost btn--sm" data-action="open-design">${icon('external', 15)}<span>${esc(t('about.design'))}</span></button>
      </section>
      ${isDesktop ? `<section class="data-card data-card--danger">
        <span class="key-logo key-logo--danger">${icon('power', 18)}</span>
        <div class="data-text"><h3>${esc(t('about.quit'))}</h3><p>${esc(t('about.quitHint'))}</p></div>
        <button type="button" class="btn btn--ghost btn--sm key-remove" data-action="win-quit">${icon('close', 15)}<span>${esc(t('about.quit'))}</span></button>
      </section>` : ''}
    </div>
  </div>`;
}

// ------------------------------------------------------------- design check UI

function designPageHtml() {
  const activeTheme = state.designTheme || (state.settings['ui.theme'] === 'dark' ? 'dark' : state.settings['ui.theme'] === 'light' ? 'light' : null);
  const swatches = [
    ['bg', 'bg'], ['surface', 'surface'], ['surface-muted', 'surface-muted'], ['card', 'card'],
    ['accent', 'accent'], ['accent-soft', 'accent-soft'], ['text', 'text'], ['text-muted', 'text-muted'],
    ['danger', 'danger'], ['danger-bg', 'danger-bg'], ['success', 'success'], ['warning', 'warning'],
  ].map(([role, varName]) => `<div class="swatch-card"><span class="swatch" style="background: var(--color-${varName})"></span><div><strong>${role}</strong><code>--color-${varName}</code></div></div>`).join('');
  const typeRows = [
    ['display', 'The quiet helper in the corner.'],
    ['xl', 'Ask by voice or text — I am right here.'],
    ['lg', 'Timers, memories and forecasts, kept local.'],
    ['md', 'Settings section title with a clear hierarchy.'],
    ['base', 'Body copy stays calm and readable at 15 pixels, with a comfortable line height.'],
    ['sm', 'Secondary hints and helper text live here.'],
    ['xs', 'OVERLINE LABEL · 11 PX'],
  ].map(([token, sample]) => `<div class="type-row"><code>--fs-${token}</code><p class="type-${token}">${sample}</p></div>`).join('');
  const mascotStates = [
    ['idle', 'Idle'], ['listening', 'Listening'], ['thinking', 'Thinking'], ['speaking', 'Speaking'], ['rest', 'Rest'],
  ].map(([stateName, label]) => `<div class="mascot-sample">${mascotSvg(stateName, 'mascot--sample')}<span>${label}</span></div>`).join('');
  return `<div class="design-page">
    <header class="design-top">
      <div class="brand-lockup">${brandMark('md')}<span class="brand-word">Qwark</span><span class="design-crumb">design system check</span></div>
      <div class="design-top-actions">
        <button type="button" class="btn btn--ghost btn--sm ${activeTheme === 'light' ? 'is-active' : ''}" data-action="design-theme" data-theme-value="light">${icon('sun', 15)}<span>${esc(t('design.light'))}</span></button>
        <button type="button" class="btn btn--ghost btn--sm ${activeTheme === 'dark' ? 'is-active' : ''}" data-action="design-theme" data-theme-value="dark">${icon('moon', 15)}<span>${esc(t('design.dark'))}</span></button>
        <button type="button" class="btn btn--secondary btn--sm" data-action="design-back">${icon('arrow-left', 15)}<span>${esc(t('design.back'))}</span></button>
      </div>
    </header>
    <main class="design-main" id="main">
      <div class="design-intro">
        <span class="eyebrow">${icon('palette', 13)} internal check page</span>
        <h1 id="designHeading" tabindex="-1">${esc(t('design.title'))}</h1>
        <p>${esc(t('design.lede'))}</p>
      </div>

      <section class="design-section">
        <h2>${esc(t('design.palette'))}</h2>
        <p class="design-note">${esc(t('design.paletteHint'))}</p>
        <div class="swatch-grid">${swatches}</div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.type'))}</h2>
        <div class="card design-card">${typeRows}</div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.buttons'))}</h2>
        <div class="card design-card design-wrap">
          <button type="button" class="btn btn--primary">${icon('spark', 16)}<span>Primary action</span></button>
          <button type="button" class="btn btn--secondary">${icon('settings', 16)}<span>Secondary</span></button>
          <button type="button" class="btn btn--ghost">${icon('copy', 16)}<span>Ghost button</span></button>
          <button type="button" class="btn btn--danger">${icon('trash', 16)}<span>Danger</span></button>
          <button type="button" class="icon-btn icon-btn--secondary" aria-label="Icon button">${icon('history', 18)}</button>
          <button type="button" class="btn btn--primary btn--sm">Small</button>
          <button type="button" class="btn btn--primary btn--lg">${icon('spark', 18)}<span>Large action</span></button>
          <button type="button" class="btn btn--primary" disabled>Disabled</button>
          <button type="button" class="btn btn--secondary" aria-busy="true"><span class="spinner" aria-hidden="true"></span><span>Working…</span></button>
        </div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.fields'))}</h2>
        <div class="card design-card design-form-grid">
          <div class="field-block"><label class="field-label" for="demoName">Text field</label><input class="input" id="demoName" type="text" value="Иван" autocomplete="off"></div>
          <div class="field-block"><label class="field-label" for="demoSelect">Select</label><div class="select-wrap"><select class="select" id="demoSelect"><option>Neutral</option><option>By name</option><option>Formal</option></select>${icon('chevron-down', 16, 'select-chevron')}</div></div>
          <div class="field-block"><label class="field-label" for="demoError">Error field</label><input class="input is-invalid" id="demoError" type="text" value="not-a-key" aria-invalid="true" aria-describedby="demoErrorHint"><p class="field-hint field-hint--error" id="demoErrorHint">That key looks too short.</p></div>
          <div class="field-block"><label class="field-label" for="demoDisabled">Disabled</label><input class="input" id="demoDisabled" type="text" value="Read only" disabled></div>
          <div class="field-block field-block--full"><label class="field-label" for="demoTextarea">Textarea</label><textarea class="input textarea" id="demoTextarea" rows="3">A quiet helper that keeps your notes, timers and memories on this computer.</textarea></div>
          <div class="demo-line"><span class="row-label" id="demoSwitchOn">Switch on</span><button type="button" class="switch is-on" role="switch" aria-checked="true" aria-labelledby="demoSwitchOn"><span class="switch-thumb"></span></button></div>
          <div class="demo-line"><span class="row-label" id="demoSwitchOff">Switch off</span><button type="button" class="switch" role="switch" aria-checked="false" aria-labelledby="demoSwitchOff"><span class="switch-thumb"></span></button></div>
          <div class="demo-line demo-line--wide"><label class="row-label" for="demoRange">Volume</label><input type="range" class="range" id="demoRange" min="0" max="100" value="70" style="--range-progress:70%"><output class="range-value">70%</output></div>
        </div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.pills'))}</h2>
        <div class="card design-card design-wrap">
          <span class="pill pill--ok"><span class="pill-dot"></span><span>Configured</span></span>
          <span class="pill pill--error"><span class="pill-dot"></span><span>Test failed</span></span>
          <span class="pill pill--warning"><span class="pill-dot"></span><span>Needs attention</span></span>
          <span class="pill pill--accent"><span class="pill-dot"></span><span>Selected</span></span>
          <span class="pill pill--neutral"><span class="pill-dot"></span><span>Not set</span></span>
          <span class="pill pill--neutral"><span class="spinner" aria-hidden="true"></span><span>Testing…</span></span>
          <button type="button" class="btn btn--ghost" data-action="design-copy-demo">${icon('copy', 15)}<span>Copy demo toast</span></button>
          <button type="button" class="btn btn--ghost" data-action="design-toast-demo">${icon('bell', 15)}<span>Notification toast</span></button>
        </div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.bubbles'))}</h2>
        <div class="card design-card design-bubbles">
          <div class="msg msg--user"><div class="bubble"><div class="bubble-text">Tell me the time</div></div></div>
          <div class="msg msg--assistant"><div class="bubble"><div class="bubble-text">It's 14:07.</div></div><div class="msg-footer"><div class="msg-actions"><button type="button" class="msg-action">${icon('play', 13)}<span>Read it aloud again</span></button><button type="button" class="msg-action">${icon('copy', 13)}<span>Copy the reply</span></button></div></div></div>
          <div class="msg msg--assistant is-error"><div class="bubble"><div class="bubble-tag">${icon('alert', 14)}<span>Error</span></div><div class="bubble-text">I couldn't reach the model. Check the saved key or start the local server.</div></div></div>
          <div class="msg msg--assistant is-stopped"><div class="bubble"><div class="bubble-tag">${icon('stop', 14)}<span>Stopped</span></div><div class="bubble-text">You stopped the reply.</div></div></div>
        </div>
      </section>

      <section class="design-section">
        <h2>${esc(t('design.mascot'))}</h2>
        <p class="design-note">${esc(t('design.mascotStates'))}</p>
        <div class="card design-card mascot-row">${mascotStates}</div>
      </section>
    </main>
  </div>`;
}

// ------------------------------------------------------------------ chat logic

function clearChatForNewConversation() {
  state.currentConversationId = null;
  state.messages = [];
  state.messagesLoading = false;
  state.historyOpen = false;
  state.draft = '';
  state.chatState = 'idle';
  state.speakingMessageId = null;
  state.editing = null;
}

function openPanel({ focus = undefined } = {}) {
  if (state.view !== 'chat') return;
  clearCollapseTimer();
  clearCornerNotice();
  state.panelOpen = true;
  state.historyOpen = false;
  renderApp();
  if (state.settings['speech.chime'] && !state.settings['speech.muted']) speech.chime('wake', speechVolume());
  // In the desktop flyout the window is only 440px wide, so the browser's 641px
  // "desktop" heuristic cannot be used: always hand the keyboard to the composer.
  const shouldFocusComposer = focus ?? (isDesktop || window.matchMedia('(min-width: 641px)').matches);
  if (shouldFocusComposer) focusSoon('#composerInput');
  else focusSoon('#panel');
  if (state.chatState === 'idle') scheduleCollapse();
}

function closePanel() {
  stopAll();
  clearCollapseTimer();
  clearCornerNotice();
  if (state.editing) {
    state.draft = state.editing.previousDraft ?? '';
    state.editing = null;
  }
  state.panelOpen = false;
  state.historyOpen = false;
  state.historyError = '';
  renderApp();
  focusSoon('.mascot-dock');
}

// ---------------------------------------------------------- editing a user message

function startEditMessage(messageId) {
  if (state.view !== 'chat' || !messageId) return;
  if (state.chatState === 'thinking' || state.chatState === 'streaming' || state.chatState === 'listening') return;
  const message = state.messages.find((m) => m.id === messageId && m.role === 'user');
  if (!message || String(message.id).startsWith('temp-')) return;
  if (state.chatState === 'speaking') {
    speech.stopSpeaking();
    state.speakingMessageId = null;
    state.chatState = 'idle';
  }
  clearCollapseTimer();
  if (!state.editing) {
    const input = document.getElementById('composerInput');
    if (input) state.draft = input.value;
    state.editing = {
      messageId,
      conversationId: message.conversation_id || state.currentConversationId || null,
      previousDraft: state.draft,
    };
  } else {
    state.editing.messageId = messageId;
    state.editing.conversationId = message.conversation_id || state.currentConversationId || state.editing.conversationId;
  }
  state.draft = message.content || '';
  state.historyOpen = false;
  renderApp();
  focusSoon('#composerInput');
}

function cancelEditMessage() {
  if (!state.editing) return;
  const previous = state.editing.previousDraft ?? '';
  state.editing = null;
  state.draft = previous;
  renderApp();
  focusSoon('#composerInput');
  if (state.chatState === 'idle') scheduleCollapse();
}

function togglePanel() {
  if (state.panelOpen) closePanel();
  else openPanel();
}

function wakeHotkey() {
  if (state.view === 'onboarding' || state.view === 'loading' || state.view === 'boot-error') return;
  suppressPanelMotion = true;
  try {
    if (state.view === 'settings') {
      closeSettings();
      openPanel();
      return;
    }
    if (state.view === 'design') {
      closeDesign({ render: false });
      state.view = 'chat';
      renderApp();
      openPanel();
      return;
    }
    togglePanel();
  } finally {
    suppressPanelMotion = false;
  }
}

function newChat() {
  stopAll();
  clearCollapseTimer();
  clearChatForNewConversation();
  state.historyError = '';
  renderApp();
  focusSoon('#composerInput');
  scheduleCollapse();
}

async function openHistory() {
  if (state.chatState !== 'idle') stopAll();
  clearCollapseTimer();
  state.historyOpen = true;
  state.historyLoading = true;
  state.historyError = '';
  renderApp();
  focusSoon('#historyDrawer [data-action="close-history"]');
  try {
    const result = await api.listConversations();
    state.conversations = result.conversations || [];
    state.historyLoading = false;
  } catch (error) {
    state.historyLoading = false;
    state.historyError = friendlyError(error);
  }
  if (state.historyOpen && state.panelOpen) {
    updateHistoryDrawer();
    focusSoon('#historyTitle, #historyDrawer .history-open, #historyDrawer [data-action="close-history"]');
  }
}

function closeHistory() {
  state.historyOpen = false;
  state.historyError = '';
  renderApp();
  focusSoon('#composerForm [data-action="toggle-mic"]');
}

async function loadConversation(id) {
  if (!id) return;
  stopAll();
  clearCollapseTimer();
  const previousId = state.currentConversationId;
  const previousMessages = state.messages;
  state.historyOpen = false;
  state.historyError = '';
  state.messagesLoading = true;
  state.messages = [];
  state.currentConversationId = id;
  state.draft = '';
  state.chatState = 'idle';
  state.editing = null;
  renderApp();
  try {
    const result = await api.listMessages(id);
    state.messages = result.messages || [];
    state.messagesLoading = false;
  } catch (error) {
    state.messagesLoading = false;
    state.messages = previousMessages;
    state.currentConversationId = previousId;
    showToast({ kind: 'error', message: friendlyError(error) });
  }
  renderMessages({ scroll: true });
  updateComposer();
  updatePanelStatus();
  focusSoon('#composerInput');
  scheduleCollapse();
}

function askDeleteConversation(id, title) {
  openConfirm({
    title: t('history.deleteTitle'),
    body: t('history.deleteBody', { title: title || t('history.untitled') }),
    confirmLabel: t('delete'),
    danger: true,
    onConfirm: async () => {
      try {
        await api.deleteConversation(id);
        const drawerWasOpen = state.historyOpen;
        state.conversations = state.conversations.filter((c) => c.id !== id);
        if (state.currentConversationId === id) {
          clearChatForNewConversation();
          state.historyOpen = drawerWasOpen;
        }
        showToast({ kind: 'success', message: t('history.deleted') });
        if (state.panelOpen) {
          renderApp();
          if (state.historyOpen) focusSoon('#historyTitle, #historyDrawer .history-open, #historyDrawer [data-action="close-history"]');
          else focusSoon('#composerInput');
        }
      } catch (error) {
        showToast({ kind: 'error', message: friendlyError(error) });
        throw error;
      }
    },
  });
}

function submitComposer() {
  if (state.chatState === 'thinking' || state.chatState === 'streaming') {
    stopAll();
    return;
  }
  if (state.chatState === 'listening') stopVoiceListening();
  const input = document.getElementById('composerInput');
  if (input) state.draft = input.value;
  const text = state.draft.trim();
  if (!text) return;
  if (text.length > 4000) {
    showToast({ kind: 'error', message: t('chat.tooLong') });
    return;
  }
  const editMessageId = state.editing ? state.editing.messageId : null;
  sendMessage(text, { editMessageId });
}

async function sendMessage(rawText, { editMessageId = null } = {}) {
  const text = String(rawText ?? '').trim();
  if (!text) return;
  if (state.chatState === 'thinking' || state.chatState === 'streaming') return;
  if (text.length > 4000) {
    showToast({ kind: 'error', message: t('chat.tooLong') });
    return;
  }
  if (state.chatState === 'listening') stopVoiceListening();
  if (state.chatState === 'speaking') {
    speech.stopSpeaking();
    state.speakingMessageId = null;
    state.chatState = 'idle';
  }
  clearCollapseTimer();
  state.historyOpen = false;
  const editingId = editMessageId || null;
  if (state.editing) {
    // An edited message replaces itself and every reply after it; the server drops
    // the same branch before it stores the edited text, so mirror that locally now.
    if (editingId) {
      const at = state.messages.findIndex((m) => m.id === editingId && m.role === 'user');
      if (at >= 0) state.messages.splice(at);
    }
    state.editing = null;
  }
  const userTempId = `temp-user-${++tempSeq}`;
  const assistantTempId = `temp-assistant-${++tempSeq}`;
  const nowIso = new Date().toISOString();
  const cid = state.currentConversationId || '';
  state.messages.push({ id: userTempId, conversation_id: cid, role: 'user', content: text, meta: {}, created_at: nowIso });
  state.messages.push({ id: assistantTempId, conversation_id: cid, role: 'assistant', content: '', meta: { streaming: true, thinking: true }, created_at: nowIso });
  state.draft = '';
  const input = document.getElementById('composerInput');
  if (input) {
    input.value = '';
    autoGrow(input);
  }
  state.chatState = 'thinking';
  const controller = new AbortController();
  const job = {
    controller, userTempId, assistantTempId, conversationId: state.currentConversationId,
    text: '', started: false, completed: false, rawText: text, editMessageId: editingId,
  };
  state.streaming = job;
  updateComposer();
  updatePanelStatus();
  renderMessages({ scroll: true });
  focusSoon('#composerInput');

  try {
    await streamChat({
      conversationId: job.conversationId,
      text,
      editMessageId: editingId,
      signal: controller.signal,
      onEvent: (name, payload) => handleChatEvent(job, name, payload),
    });
    if (state.streaming === job && !job.completed) {
      failLocal(job, t('chat.noReply'));
    }
  } catch (error) {
    if (error && error.name === 'AbortError') {
      if (state.streaming === job) stopAll();
      return;
    }
    if (state.streaming !== job) return;
    if (job.started) {
      markInterrupted(job);
    } else {
      const message = error instanceof ApiError && error.code !== 'network' ? error.message : t('chat.offline');
      failLocal(job, message);
    }
  }
}

function handleChatEvent(job, name, payload) {
  if (state.streaming !== job) return;
  if (name === 'conversation' && payload?.conversation) {
    const conversation = payload.conversation;
    job.conversationId = conversation.id;
    state.currentConversationId = conversation.id;
    upsertConversation(conversation);
    for (const message of state.messages) message.conversation_id = conversation.id;
  } else if (name === 'user' && payload?.message) {
    const message = payload.message;
    const temp = state.messages.find((m) => m.id === job.userTempId);
    if (temp) {
      temp.id = message.id;
      temp.conversation_id = message.conversation_id;
      temp.created_at = message.created_at;
    }
    const row = document.querySelector(`[data-message-id="${job.userTempId}"]`);
    if (row) row.dataset.messageId = message.id;
    job.userTempId = message.id;
  } else if (name === 'delta' && typeof payload?.text === 'string') {
    job.started = true;
    job.text += payload.text;
    const message = state.messages.find((m) => m.id === job.assistantTempId);
    if (message) {
      message.content = job.text;
      message.meta = { ...(message.meta || {}), thinking: false };
    }
    if (state.chatState === 'thinking') {
      state.chatState = 'streaming';
      updateComposer();
      updatePanelStatus();
    }
    const row = document.querySelector(`[data-message-id="${job.assistantTempId}"]`);
    if (row) {
      row.classList.remove('is-thinking');
      row.classList.add('has-text');
      const bubble = row.querySelector('.bubble');
      if (bubble) bubble.classList.add('has-text');
      const textEl = row.querySelector('.bubble-text');
      if (textEl) textEl.textContent = job.text;
    }
    scrollMessages(false);
  } else if (name === 'completed' && payload?.message) {
    finalizeCompleted(job, payload);
  }
}

function finalizeCompleted(job, payload) {
  job.completed = true;
  state.streaming = null;
  const serverMessage = payload.message;
  const index = state.messages.findIndex((m) => m.id === job.assistantTempId);
  if (index >= 0) state.messages[index] = serverMessage;
  else state.messages.push(serverMessage);
  if (payload.conversation) {
    upsertConversation(payload.conversation);
    state.currentConversationId = payload.conversation.id;
    for (const message of state.messages) message.conversation_id = payload.conversation.id;
  }
  state.chatState = 'idle';
  state.speakingMessageId = null;
  renderMessages({ scroll: true });
  updateComposer();
  updatePanelStatus();
  const meta = serverMessage.meta || {};
  if (!meta.error && !meta.stopped && String(serverMessage.content || '').trim()) {
    speakText(serverMessage.content, { messageId: serverMessage.id, auto: true });
  } else {
    scheduleCollapse();
  }
}

function failLocal(job, message) {
  state.streaming = null;
  const index = state.messages.findIndex((m) => m.id === job.assistantTempId);
  const localMessage = {
    id: job.assistantTempId, conversation_id: job.conversationId || '', role: 'assistant',
    content: message, meta: { error: true, local: true, kind: 'error' }, created_at: new Date().toISOString(),
  };
  if (index >= 0) state.messages[index] = localMessage;
  else state.messages.push(localMessage);
  state.chatState = 'idle';
  state.speakingMessageId = null;
  renderMessages({ scroll: true });
  updateComposer();
  updatePanelStatus();
  scheduleCollapse();
}

function markInterrupted(job) {
  state.streaming = null;
  const index = state.messages.findIndex((m) => m.id === job.assistantTempId);
  const hasText = Boolean(job.text.trim());
  const localMessage = {
    id: job.assistantTempId, conversation_id: job.conversationId || '', role: 'assistant',
    content: hasText ? job.text : t('chat.offline'),
    meta: { kind: 'chat', error: true, interrupted: hasText, local: true },
    created_at: new Date().toISOString(),
  };
  if (index >= 0) state.messages[index] = localMessage;
  state.chatState = 'idle';
  state.speakingMessageId = null;
  renderMessages({ scroll: true });
  updateComposer();
  updatePanelStatus();
  scheduleCollapse();
}

function stopAll() {
  const job = state.streaming;
  if (job) {
    state.streaming = null;
    try { job.controller.abort(); } catch { /* already finished */ }
    const index = state.messages.findIndex((m) => m.id === job.assistantTempId);
    if (index >= 0) {
      const hasText = Boolean(job.text.trim());
      state.messages[index] = {
        ...state.messages[index],
        content: hasText ? job.text : t('chat.stoppedBubble'),
        meta: { kind: 'chat', stopped: true, local: true, hadText: hasText },
      };
    }
  }
  const wasSpeaking = state.chatState === 'speaking';
  const wasListening = state.chatState === 'listening';
  speech.stopSpeaking();
  if (wasListening) {
    state.micSession = (state.micSession || 0) + 1;
    speech.stopListening();
  }
  state.chatState = 'idle';
  state.speakingMessageId = null;
  clearCollapseTimer();
  if (state.view === 'chat' && state.panelOpen) {
    if (job || wasSpeaking) renderMessages({ scroll: true });
    updateComposer();
    updatePanelStatus();
  }
  if (!job && !wasSpeaking && !wasListening) scheduleCollapse();
}

// ----------------------------------------------------------------------- voice

/** Speech volume as 0..1; the default setting is 0 (silent until raised). */
function speechVolume() {
  const raw = Number(state.settings['speech.volume'] ?? 0);
  if (!Number.isFinite(raw)) return 0;
  return Math.max(0, Math.min(1, raw / 100));
}

function ttsErrorText(reason) {
  return t(reason === 'unavailable' ? 'chat.ttsUnavailable' : 'chat.ttsFailed');
}

function speakText(text, { messageId = null, auto = false } = {}) {
  if (state.chatState === 'listening') return false;
  if (state.settings['speech.muted']) return false;
  const volume = speechVolume();
  if (volume <= 0) {
    if (!auto) showToast({ kind: 'info', message: t('chat.volumeZero'), duration: 5500 });
    return false;
  }
  if (!state.info.tts_available || !speech.ttsSupported) {
    if (!auto) showToast({ kind: 'error', message: t('chat.ttsUnavailable'), duration: 5500 });
    return false;
  }
  const voice = state.settings['speech.voice'] || 'en-ryan';
  const previousId = state.speakingMessageId;
  if (state.chatState === 'speaking' && previousId && previousId !== messageId) {
    speech.stopSpeaking();
  }
  const started = speech.speak(text, {
    voice, volume, muted: false,
    onEnd: (reason) => {
      if ((reason === 'unavailable' || reason === 'error') && !auto) {
        showToast({ kind: 'error', message: ttsErrorText(reason), duration: 5500 });
      }
      if (state.chatState === 'speaking' && state.speakingMessageId === messageId) {
        state.chatState = 'idle';
        state.speakingMessageId = null;
        updateComposer();
        updatePanelStatus();
        if (state.panelOpen) {
          const focusedReplay = document.activeElement && document.activeElement.dataset
            && document.activeElement.dataset.action === 'replay' && document.activeElement.dataset.messageId === messageId;
          renderMessages({ scroll: false });
          if (focusedReplay) focusSoon(`[data-action="replay"][data-message-id="${messageId}"]`);
        }
        scheduleCollapse();
      }
    },
  });
  if (!started) return false;
  state.chatState = 'speaking';
  state.speakingMessageId = messageId;
  clearCollapseTimer();
  if (state.view === 'chat' && state.panelOpen) {
    renderMessages({ scroll: false });
    updateComposer();
  }
  updatePanelStatus();
  return true;
}

function handleMicError(code) {
  state.chatState = 'idle';
  updateComposer();
  updatePanelStatus();
  scheduleCollapse();
  if (code === 'aborted') return;
  let message = t('chat.micError');
  if (code === 'unsupported') message = t('chat.voiceUnsupported');
  else if (code === 'not-allowed' || code === 'service-not-allowed') message = t('chat.micDenied');
  else if (code === 'no-speech') message = t('chat.micNoSpeech');
  else if (code === 'network') message = t('chat.micNetwork');
  showToast({ kind: 'error', message, duration: 6500 });
}

function stopVoiceListening() {
  state.micSession = (state.micSession || 0) + 1;
  speech.stopListening();
  if (state.chatState === 'listening') state.chatState = 'idle';
  updateComposer();
  updatePanelStatus();
  scheduleCollapse();
}

function toggleMic() {
  if (state.chatState === 'listening') {
    stopVoiceListening();
    return;
  }
  if (state.chatState === 'thinking' || state.chatState === 'streaming') return;
  if (!speech.sttSupported) {
    showToast({ kind: 'error', message: t('chat.voiceUnsupported'), duration: 6500 });
    return;
  }
  if (state.chatState === 'speaking') stopAll();
  clearCollapseTimer();
  const recognitionSetting = state.settings['speech.recognition_language'] || 'auto';
  const fallback = state.settings['speech.voice_language'] || state.settings['ui.interface_language'] || 'en';
  const comm = state.settings['speech.comm_language'] || 'auto';
  const lang = recognitionSetting === 'auto' ? (comm !== 'auto' ? comm : fallback) : recognitionSetting;
  const session = (state.micSession || 0) + 1;
  state.micSession = session;
  state.chatState = 'listening';
  updateComposer();
  updatePanelStatus();
  const input = document.getElementById('composerInput');
  if (input && window.matchMedia('(min-width: 641px)').matches) focusSoon('#composerInput');

  speech.startListening({
    language: lang,
    onInterim: (text) => {
      if (session !== state.micSession || state.chatState !== 'listening') return;
      state.draft = text;
      const el = document.getElementById('composerInput');
      if (el) {
        el.value = text;
        autoGrow(el);
      }
      updateComposer();
    },
    onFinal: (text) => {
      if (session !== state.micSession) return;
      state.micSession = session + 1;
      state.chatState = 'idle';
      state.draft = text;
      const el = document.getElementById('composerInput');
      if (el) el.value = text;
      updateComposer();
      updatePanelStatus();
      sendMessage(text);
    },
    onError: (code) => {
      if (session !== state.micSession) return;
      state.micSession = session + 1;
      handleMicError(code);
    },
    onEnd: () => {
      if (session !== state.micSession) return;
      state.micSession = session + 1;
      if (state.chatState === 'listening') {
        state.chatState = 'idle';
        updateComposer();
        updatePanelStatus();
        scheduleCollapse();
      }
    },
  });
}

// ----------------------------------------------------------- panel navigation

function openSettings(section = 'communication') {
  const id = SECTION_IDS.includes(section) ? section : 'communication';
  stopAll();
  clearCollapseTimer();
  clearCornerNotice();
  state.panelOpen = false;
  state.historyOpen = false;
  state.historyError = '';
  state.view = 'settings';
  state.settingsSection = id;
  state.settingsQuery = '';
  setRoute(`#/settings/${id}`);
  renderApp();
  refreshExtrasInBackground();
  focusSoon('#settingsHeading');
}

function closeSettings() {
  stopAll();
  clearCollapseTimer();
  state.view = 'chat';
  state.settingsQuery = '';
  setRoute('#/chat', true);
  renderApp();
  focusSoon('.mascot-dock');
}

function switchSettingsSection(section) {
  if (!SECTION_IDS.includes(section)) return;
  state.settingsSection = section;
  state.settingsQuery = '';
  setRoute(`#/settings/${section}`, true);
  renderApp();
  refreshExtrasInBackground();
  focusSoon('#settingsHeading');
}

function clearSettingsSearch({ focus = true } = {}) {
  state.settingsQuery = '';
  const input = document.getElementById('settingsSearch');
  if (input) {
    input.value = '';
    if (focus) input.focus();
  }
  const clear = document.getElementById('searchClear');
  if (clear) clear.hidden = true;
  refreshSettingsContent();
}

function openDesign() {
  stopAll();
  clearCollapseTimer();
  state.view = 'design';
  state.designTheme = null;
  setRoute('#/design');
  renderApp();
  focusSoon('#designHeading');
}

function closeDesign({ render = true } = {}) {
  state.designTheme = null;
  if (!render) return;
  state.view = state.onboardingDone ? 'chat' : 'onboarding';
  setRoute(state.onboardingDone ? '#/chat' : '#/onboarding', true);
  renderApp();
  if (state.onboardingDone) focusSoon('.mascot-dock');
}

// ------------------------------------------------------------ settings actions

async function saveSetting(key, value, el = null) {
  const previous = state.settings[key];
  const isToggleKey = ['ui.power_save', 'speech.muted', 'speech.chime', 'auto.power_actions'].includes(key);
  try {
    const result = await api.patchSetting(key, value);
    state.settings = result.settings || { ...state.settings, [key]: result.value };
    if (isToggleKey) {
      const toggle = document.querySelector(`[data-action="toggle-setting"][data-key="${key}"]`);
      if (toggle) {
        const on = state.settings[key] === true;
        toggle.classList.toggle('is-on', on);
        toggle.setAttribute('aria-checked', on ? 'true' : 'false');
      }
    }
    if (key === 'ui.interface_language') {
      applyDocumentPreferences();
      renderApp();
      focusSoon('#settingsHeading');
      return;
    }
    if (['ui.theme', 'ui.text_size', 'ui.power_save'].includes(key)) applyDocumentPreferences();
    if (['speech.voice_language', 'speech.voice', 'persona.address'].includes(key)) refreshSettingsContent();
    if (key === 'ui.collapse_timer' && Number(state.settings[key] || 0) === 0) clearCollapseTimer();
  } catch (error) {
    showToast({ kind: 'error', message: t('settings.saveError', { message: friendlyError(error) }) });
    if (el && el.isConnected) {
      if (el.dataset.action === 'toggle-setting') {
        const on = previous === true;
        el.classList.toggle('is-on', on);
        el.setAttribute('aria-checked', on ? 'true' : 'false');
      } else if ('value' in el) {
        el.value = previous ?? '';
      }
    }
    applyDocumentPreferences();
    if (key === 'ui.interface_language') renderApp();
  }
}

function toggleSetting(button) {
  const key = button.dataset.key;
  if (!key) return;
  const next = state.settings[key] !== true;
  saveSetting(key, next, button);
}

// Short greeting each neural voice reads when picked in Settings → Voices.
// Written in the voice's own language so the timbre and pronunciation are clear.
const VOICE_SAMPLES = {
  en: 'Hi! This is how I sound.',
  ru: 'Привет! Так звучит мой голос.',
  es: '¡Hola! Así suena mi voz.',
  pt: 'Olá! É assim que a minha voz soa.',
  fr: 'Bonjour ! Voici comment je sonne.',
  de: 'Hallo! So klinge ich.',
  it: 'Ciao! La mia voce suona così.',
  zh: '你好！这就是我的声音。',
  ja: 'こんにちは！これが私の声です。',
  ko: '안녕하세요! 제 목소리는 이렇게 들려요.',
  tr: 'Merhaba! Sesim böyle geliyor.',
  pl: 'Cześć! Tak brzmi mój głos.',
  uk: 'Привіт! Ось як звучить мій голос.',
  nl: 'Hallo! Zo klink ik.',
  vi: 'Xin chào! Giọng của tôi nghe như thế này.',
  id: 'Halo! Beginilah suara saya.',
};

function previewVoice(voiceId) {
  const profile = (state.voices || []).find((voice) => voice.id === voiceId);
  if (!profile) return;
  if (!state.info.tts_available || !speech.ttsSupported) {
    showToast({ kind: 'error', message: t('chat.ttsUnavailable'), duration: 5500 });
    return;
  }
  const sample = VOICE_SAMPLES[profile.language] || VOICE_SAMPLES.en;
  // A deliberate click on a voice always plays the sample, even while replies stay muted at volume 0.
  speech.speak(sample, {
    voice: voiceId,
    volume: 0.8,
    muted: false,
    onEnd: (reason) => {
      if (reason === 'unavailable' || reason === 'error') {
        showToast({ kind: 'error', message: ttsErrorText(reason), duration: 5500 });
      }
    },
  });
}

function selectVoice(voiceId, button) {
  if (!voiceId || state.settings['speech.voice'] === voiceId) return;
  saveSetting('speech.voice', voiceId, button).then(() => {
    if (state.settings['speech.voice'] === voiceId) {
      announce(t('toast.voiceSelected'));
      focusSoon(`[data-action="voice-select"][data-voice="${voiceId}"]`);
      previewVoice(voiceId);
    }
  });
}

async function runBusy(button, task) {
  const original = button ? button.innerHTML : '';
  if (button) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    button.innerHTML = '<span class="spinner" aria-hidden="true"></span>';
  }
  try {
    return await task();
  } finally {
    if (button && button.isConnected) {
      button.disabled = false;
      button.removeAttribute('aria-busy');
      button.innerHTML = original;
    }
  }
}

async function saveKey(button) {
  const input = document.getElementById('key-input-key');
  const value = input ? input.value.trim() : '';
  if (!value) {
    showToast({ kind: 'error', message: t('models.keyEmpty') });
    if (input) input.focus();
    return;
  }
  // Mirror the server's format check so obvious typos never leave the window.
  const recognised = value.startsWith('gsk_') || (value.startsWith('sk-') && !value.startsWith('sk-ant-'));
  if (value.length < 8 || /\s/.test(value) || !recognised) {
    showToast({ kind: 'error', message: t('models.keyInvalid') });
    if (input) input.focus();
    return;
  }
  if (button) button.disabled = true;
  try {
    const result = await api.addSecret(value);
    state.secretsOverview = result;
    state.keyResults.key = null;
    refreshSettingsContent();
    showToast({ kind: 'success', message: t('models.keySaved') });
    focusSoon('#key-input-key');
  } catch (error) {
    if (button) button.disabled = false;
    if (error instanceof ApiError && error.status === 422) showToast({ kind: 'error', message: t('models.keyInvalid') });
    else showToast({ kind: 'error', message: friendlyError(error) });
    if (input) input.focus();
  }
}

async function testKey(resource, button) {
  const resultEl = document.getElementById(`key-result-${resource}`);
  state.keyResults[resource] = { loading: true };
  if (resultEl) resultEl.innerHTML = resultHtml({ loading: true });
  if (button) button.disabled = true;
  const failure = t(resource === 'local' ? 'models.testLocalFailed' : 'models.testKeyFailed');
  try {
    const res = resource === 'local' ? await api.testLocal() : await api.testKey();
    state.keyResults[resource] = res.ok ? { ok: true } : { ok: false, raw: true, message: failure };
  } catch {
    state.keyResults[resource] = { ok: false, raw: true, message: failure };
  }
  refreshSettingsContent();
  focusSoon(`#key-result-${resource}`);
}

function askRemoveKeys() {
  openConfirm({
    title: t('models.key.removeTitle'),
    body: t('models.key.removeBody'),
    confirmLabel: t('models.key.remove'),
    danger: true,
    onConfirm: async () => {
      const res = await api.deleteSecret();
      state.secretsOverview = res;
      state.keyResults.key = null;
      refreshSettingsContent();
      showToast({ kind: 'success', message: t('models.keyDeleted') });
    },
  });
}

async function toggleAutostart() {
  if (state.autostartBusy) return;
  const current = Boolean(state.autostart?.enabled);
  state.autostartBusy = true;
  const switchEl = document.querySelector('[data-action="toggle-autostart"]');
  if (switchEl) switchEl.disabled = true;
  try {
    const info = await api.setAutostart(!current);
    state.autostart = info;
    state.autostartBusy = false;
    refreshSettingsContent();
    focusSoon('[data-action="toggle-autostart"]');
    showToast({ kind: 'success', message: info.enabled ? t('autostart.toastOn') : t('autostart.toastOff') });
  } catch {
    state.autostartBusy = false;
    try {
      state.autostart = await api.getAutostart();
    } catch { /* keep the last known state */ }
    refreshSettingsContent();
    focusSoon('[data-action="toggle-autostart"]');
    showToast({ kind: 'error', message: t('autostart.toastFailed') });
  }
}

async function saveGithubToken(button) {
  const input = document.getElementById('githubToken');
  const token = input ? input.value.trim() : '';
  if (!token) {
    showToast({ kind: 'error', message: t('github.tokenEmpty') });
    if (input) input.focus();
    return;
  }
  await runBusy(button, async () => {
    try {
      const info = await api.saveGithubToken(token);
      state.githubInfo = info;
      state.githubLogin = null;
      state.githubResult = null;
      refreshSettingsContent();
      showToast({ kind: 'success', message: t('github.tokenSaved') });
      focusSoon('#githubToken');
    } catch (error) {
      showToast({ kind: 'error', message: friendlyError(error) });
    }
  });
}

async function saveGithubRepo(button) {
  const input = document.getElementById('githubRepo');
  const repo = input ? input.value.trim() : '';
  state.githubBusy = 'repo';
  if (button) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    button.innerHTML = '<span class="spinner" aria-hidden="true"></span>';
  }
  try {
    const info = await api.saveGithubRepo(repo);
    state.githubInfo = info;
    state.githubBusy = null;
    refreshSettingsContent();
    showToast({ kind: 'success', message: t('github.repoSaved') });
    focusSoon('#githubRepo');
  } catch (error) {
    state.githubBusy = null;
    showToast({ kind: 'error', message: friendlyError(error) });
    if (button && button.isConnected) {
      button.disabled = false;
      button.removeAttribute('aria-busy');
      button.innerHTML = `${icon('check', 15)}<span>${esc(t('github.saveRepo'))}</span>`;
    }
  }
}

async function testGithub() {
  state.githubBusy = 'test';
  state.githubResult = { loading: true };
  refreshSettingsContent();
  try {
    const res = await api.testGithub();
    state.githubResult = { ok: Boolean(res.ok), message: res.message || '', raw: false };
    if (res.ok) {
      const match = String(res.message || '').match(/@([A-Za-z0-9-]+)/);
      if (match) state.githubLogin = match[1];
    }
  } catch (error) {
    state.githubResult = { ok: false, message: friendlyError(error) };
  }
  state.githubBusy = null;
  refreshSettingsContent();
  focusSoon('#github-result');
}

function askRemoveGithub() {
  openConfirm({
    title: t('github.removeTitle'),
    body: t('github.removeBody'),
    confirmLabel: t('github.remove'),
    danger: true,
    onConfirm: async () => {
      const info = await api.deleteGithubToken();
      state.githubInfo = info;
      state.githubLogin = null;
      state.githubResult = null;
      refreshSettingsContent();
      showToast({ kind: 'success', message: t('github.tokenRemoved') });
    },
  });
}

async function deleteSchedule(id, button) {
  if (!id) return;
  await runBusy(button, async () => {
    try {
      await api.deleteSchedule(id);
      state.schedules = state.schedules.filter((schedule) => schedule.id !== id);
      refreshSettingsContent();
      showToast({ kind: 'success', message: t('toast.scheduleDeleted') });
      announce(t('auto.schedules.deleted'));
    } catch (error) {
      showToast({ kind: 'error', message: friendlyError(error) });
    }
  });
}

async function addMemoryFromInput() {
  const input = document.getElementById('memoryInput');
  const content = input ? input.value.trim() : '';
  if (!content) {
    showToast({ kind: 'error', message: t('memory.emptyInput') });
    if (input) input.focus();
    return;
  }
  const normalizeFact = (text) => String(text || '').toLowerCase().replaceAll('ё', 'е').replace(/\s+/g, ' ').trim();
  if ((state.memories || []).some((memory) => normalizeFact(memory.content) === normalizeFact(content))) {
    showToast({ kind: 'error', message: t('memory.duplicate') });
    if (input) input.focus();
    return;
  }
  const form = document.getElementById('memoryAddForm');
  const button = form ? form.querySelector('button[type="submit"]') : null;
  if (button) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    button.innerHTML = '<span class="spinner" aria-hidden="true"></span>';
  }
  try {
    const result = await api.addMemory(content);
    state.memories.push(result.memory);
    refreshSettingsContent();
    showToast({ kind: 'success', message: t('memory.added') });
    focusSoon('#memoryInput');
  } catch (error) {
    showToast({ kind: 'error', message: friendlyError(error) });
    if (button && button.isConnected) {
      button.disabled = false;
      button.removeAttribute('aria-busy');
      button.innerHTML = `${icon('plus', 15)}<span>${esc(t('memory.add'))}</span>`;
    }
  }
}

async function deleteMemory(id, button) {
  if (!id) return;
  await runBusy(button, async () => {
    try {
      await api.deleteMemory(id);
      state.memories = state.memories.filter((memory) => memory.id !== id);
      refreshSettingsContent();
      showToast({ kind: 'success', message: t('memory.deleted') });
      focusSoon('#memoryInput');
    } catch (error) {
      showToast({ kind: 'error', message: friendlyError(error) });
    }
  });
}

async function exportData(button) {
  state.exporting = true;
  if (button) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    button.innerHTML = '<span class="spinner" aria-hidden="true"></span>';
  }
  try {
    const data = await api.exportData();
    downloadJson(`qwark-export-${formatIsoDate()}.json`, data);
    showToast({ kind: 'success', message: t('memory.exported') });
  } catch (error) {
    showToast({ kind: 'error', message: friendlyError(error) });
  }
  state.exporting = false;
  if (button && button.isConnected) {
    button.disabled = false;
    button.removeAttribute('aria-busy');
    button.innerHTML = `${icon('download', 15)}<span>${esc(t('memory.export'))}</span>`;
  }
}

function askClearHistory() {
  openConfirm({
    title: t('memory.clearTitle'),
    body: t('memory.clearBody'),
    confirmLabel: t('memory.clear'),
    danger: true,
    onConfirm: async () => {
      await api.clearHistory();
      state.conversations = [];
      state.currentConversationId = null;
      state.messages = [];
      state.liveConversation = null;
      state.historyError = '';
      showToast({ kind: 'success', message: t('memory.cleared') });
    },
  });
}

function askReplayOnboarding() {
  openConfirm({
    title: t('about.onboardingTitle'),
    body: t('about.onboardingBody'),
    confirmLabel: t('about.onboarding'),
    danger: false,
    onConfirm: async () => {
      await api.resetOnboarding();
      stopAll();
      clearCollapseTimer();
      state.onboardingDone = false;
      state.view = 'onboarding';
      state.panelOpen = false;
      state.historyOpen = false;
      syncOnboardingDraft();
      setRoute('#/onboarding', true);
      renderApp();
      focusSoon('#onbStepTitle');
    },
  });
}

// ------------------------------------------------------------------ copy/chat actions

async function copyToClipboard(text) {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch { /* fall back below */ }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.top = '-1000px';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch {
    return false;
  }
}

async function copyMessage(messageId, button) {
  const message = state.messages.find((m) => m.id === messageId);
  if (!message) return;
  const ok = await copyToClipboard(message.content || '');
  if (!ok) {
    showToast({ kind: 'error', message: t('error') });
    return;
  }
  announce(t('copied'));
  if (button && button.isConnected) {
    const original = button.innerHTML;
    button.innerHTML = `${icon('check', 13)}<span>${esc(t('copied'))}</span>`;
    button.classList.add('is-done');
    window.setTimeout(() => {
      if (button.isConnected) {
        button.innerHTML = original;
        button.classList.remove('is-done');
      }
    }, 1800);
  }
}

// ------------------------------------------------------------------ click router

async function handleClick(event) {
  const target = event.target.closest('[data-action]');
  if (!target) return;
  const action = target.dataset.action;
  switch (action) {
    case 'toggle-panel': togglePanel(); break;
    case 'open-panel': openPanel(); break;
    case 'close-panel': closePanel(); break;
    case 'new-chat': newChat(); break;
    case 'open-history': openHistory(); break;
    case 'close-history': closeHistory(); break;
    case 'open-settings': openSettings(target.dataset.section || state.settingsSection || 'communication'); break;
    case 'settings-close': closeSettings(); break;
    case 'settings-section': switchSettingsSection(target.dataset.section); break;
    case 'settings-search-clear': clearSettingsSearch(); break;
    case 'send-suggestion':
      if (target.dataset.text && state.chatState === 'idle') sendMessage(target.dataset.text);
      break;
    case 'confirm-pending':
      if (target.dataset.text && state.chatState !== 'thinking' && state.chatState !== 'streaming') sendMessage(target.dataset.text);
      break;
    case 'toggle-mic': toggleMic(); break;
    case 'replay': {
      const messageId = target.dataset.messageId;
      if (state.chatState === 'speaking' && state.speakingMessageId === messageId) {
        stopAll();
        focusSoon(`[data-action="replay"][data-message-id="${messageId}"]`);
      } else if (state.chatState !== 'thinking' && state.chatState !== 'streaming') {
        const message = state.messages.find((m) => m.id === messageId);
        if (message) {
          const started = speakText(message.content, { messageId, auto: false });
          if (started) focusSoon(`[data-action="replay"][data-message-id="${messageId}"]`);
        }
      }
      break;
    }
    case 'copy-message': copyMessage(target.dataset.messageId, target); break;
    case 'edit-message': startEditMessage(target.dataset.messageId); break;
    case 'cancel-edit': cancelEditMessage(); break;
    case 'toggle-setting': toggleSetting(target); break;
    case 'voice-select': selectVoice(target.dataset.voice, target); break;
    case 'key-save': saveKey(target); break;
    case 'key-test': testKey(target.dataset.resource, target); break;
    case 'key-remove': askRemoveKeys(); break;
    case 'toggle-autostart': toggleAutostart(); break;
    case 'win-minimize': minimizeWindow(); break;
    case 'win-close-settings': closeSettings(); break;
    case 'win-quit': quitApp(); break;
    case 'github-save-token': saveGithubToken(target); break;
    case 'github-save-repo': saveGithubRepo(target); break;
    case 'github-test': testGithub(); break;
    case 'github-remove': askRemoveGithub(); break;
    case 'schedule-delete': deleteSchedule(target.dataset.id, target); break;
    case 'memory-delete': deleteMemory(target.dataset.id, target); break;
    case 'export-data': exportData(target); break;
    case 'clear-history-request': askClearHistory(); break;
    case 'replay-onboarding': askReplayOnboarding(); break;
    case 'open-design': openDesign(); break;
    case 'design-back': closeDesign(); break;
    case 'design-theme':
      state.designTheme = target.dataset.themeValue === 'dark' ? 'dark' : 'light';
      applyDocumentPreferences();
      renderApp();
      break;
    case 'design-copy-demo':
      copyToClipboard('Qwark design system check').then((ok) => showToast({ kind: ok ? 'success' : 'error', message: ok ? t('copied') : t('error') }));
      break;
    case 'design-toast-demo':
      showToast({ kind: 'notification', message: 'Sample notification: a timer is up.', duration: 9000 });
      break;
    case 'onb-back':
      if (state.onboardingStep > 1) {
        state.onboardingStep -= 1;
        state.onboardingError = '';
        renderApp();
        focusSoon('#onbStepTitle');
      }
      break;
    case 'load-conversation': loadConversation(target.dataset.id); break;
    case 'ask-delete-conversation': askDeleteConversation(target.dataset.id, target.dataset.title); break;
    case 'modal-cancel': closeConfirm(); break;
    case 'modal-confirm': confirmModal(target); break;
    case 'toast-dismiss':
      if (target.dataset.toastId) dismissToast(Number(target.dataset.toastId));
      break;
    case 'boot-retry':
      state.view = 'loading';
      state.bootError = null;
      renderApp();
      loadBootstrap({ initial: true });
      break;
    default: break;
  }
}

function handleContextMenu(event) {
  const dock = event.target.closest('.mascot-dock');
  if (!dock) return;
  event.preventDefault();
  if (state.onboardingDone) openSettings(state.settingsSection || 'communication');
}

// ------------------------------------------------------------------- input/change

function handleInput(event) {
  const el = event.target;
  if (el.dataset && el.dataset.onboardingInput) {
    const field = el.dataset.onboardingInput;
    state.onboardingDraft[field] = el.value;
    if (state.onboardingError) clearOnboardingError();
    return;
  }
  if (el.id === 'settingsSearch') {
    state.settingsQuery = el.value;
    const clear = document.getElementById('searchClear');
    if (clear) clear.hidden = !el.value.trim();
    refreshSettingsContent();
    return;
  }
  if (el.id === 'composerInput') {
    state.draft = el.value;
    autoGrow(el);
    updateComposer();
    clearCollapseTimer();
    if (!state.draft.trim() && state.chatState === 'idle') scheduleCollapse();
    return;
  }
  if (el.matches && el.matches('input[type="range"][data-setting-key]')) {
    const min = Number(el.min || 0);
    const max = Number(el.max || 100);
    const value = Number(el.value || 0);
    const pct = max > min ? ((value - min) / (max - min)) * 100 : 0;
    el.style.setProperty('--range-progress', `${pct}%`);
    const output = document.getElementById(`out-${el.dataset.settingKey}`);
    if (output) output.textContent = `${value}${el.dataset.unit || ''}`;
  }
}

function handleChange(event) {
  const el = event.target;
  if (el.dataset && el.dataset.onboardingRadio) {
    const kind = el.dataset.onboardingRadio;
    if (kind === 'mode' || kind === 'address') {
      state.onboardingDraft[kind] = el.value;
      const fieldset = el.closest('fieldset');
      if (fieldset) {
        fieldset.querySelectorAll('.choice-card').forEach((label) => {
          const input = label.querySelector('input');
          const on = Boolean(input && input.value === el.value);
          label.classList.toggle('is-selected', on);
        });
      }
      if (kind === 'address') {
        const block = document.getElementById('customAddressBlock');
        if (block) block.hidden = el.value !== 'custom';
        if (el.value === 'custom') focusSoon('#onbCustom');
      }
      clearOnboardingError();
    } else if (kind === 'language') {
      const code = LANGUAGES.some((l) => l.code === el.value) ? el.value : 'en';
      state.onboardingDraft.language = code;
      state.settings['ui.interface_language'] = code;
      setLanguage(code);
      renderApp();
      focusSoon('input[name="onbLang"]:checked');
    }
    return;
  }
  if (el.dataset && el.dataset.settingKey) {
    const key = el.dataset.settingKey;
    let value;
    if (el.tagName === 'SELECT') {
      value = el.dataset.valueType === 'number' ? Number(el.value) : el.value;
    } else if (el.type === 'range') {
      value = Number(el.value);
    } else {
      value = el.value;
    }
    saveSetting(key, value, el);
  }
}

function handleSubmit(event) {
  const form = event.target;
  if (!form || !form.id) return;
  if (form.id === 'onboardingForm') {
    event.preventDefault();
    handleOnboardingSubmit();
  } else if (form.id === 'composerForm') {
    event.preventDefault();
    submitComposer();
  } else if (form.id === 'memoryAddForm') {
    event.preventDefault();
    addMemoryFromInput();
  }
}

// ------------------------------------------------------------------- keyboard

function trapFocus(event, container) {
  if (!container) return;
  const focusables = Array.from(container.querySelectorAll(
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
  )).filter((el) => el.offsetParent !== null || el === document.activeElement);
  if (!focusables.length) {
    event.preventDefault();
    container.focus();
    return;
  }
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  const active = document.activeElement;
  if (event.shiftKey && (active === first || !container.contains(active))) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && (active === last || !container.contains(active))) {
    event.preventDefault();
    first.focus();
  }
}

function handleKeydown(event) {
  const key = (event.key || '').toLowerCase();

  // Global wake / collapse hotkey while the Qwark tab has focus.
  if (event.ctrlKey && event.altKey && (event.code === 'KeyQ' || key === 'q')) {
    event.preventDefault();
    wakeHotkey();
    return;
  }

  if (key === 'escape') {
    if (state.confirm) {
      event.preventDefault();
      closeConfirm();
      return;
    }
    if (state.view === 'settings') {
      event.preventDefault();
      if (document.activeElement && document.activeElement.id === 'settingsSearch' && state.settingsQuery.trim()) {
        clearSettingsSearch();
      } else {
        closeSettings();
      }
      return;
    }
    if (state.view === 'design') {
      event.preventDefault();
      closeDesign();
      return;
    }
    if (state.view === 'chat' && state.panelOpen) {
      if (state.editing) {
        event.preventDefault();
        cancelEditMessage();
      } else if (state.historyOpen) {
        event.preventDefault();
        closeHistory();
      } else {
        event.preventDefault();
        closePanel();
      }
      return;
    }
  }

  if (key === 'tab') {
    if (state.confirm) {
      trapFocus(event, document.querySelector('.modal-card'));
      return;
    }
    if (state.view === 'chat' && state.panelOpen && state.historyOpen) {
      trapFocus(event, document.querySelector('#historyDrawer .drawer'));
      return;
    }
  }

  const target = event.target;
  if (target && target.id === 'composerInput' && key === 'enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    if (state.chatState === 'thinking' || state.chatState === 'streaming') return;
    state.draft = target.value;
    submitComposer();
  }
}

// ----------------------------------------------------------------------- boot

document.addEventListener('click', handleClick);
document.addEventListener('contextmenu', handleContextMenu);
document.addEventListener('input', handleInput);
document.addEventListener('change', handleChange);
document.addEventListener('submit', handleSubmit);
document.addEventListener('keydown', handleKeydown);
window.addEventListener('popstate', onLocationChange);

window.addEventListener('beforeunload', () => {
  try { speech.stopSpeaking(); } catch { /* page is going away */ }
});

init();

async function init() {
  state = freshState();
  renderToasts();
  renderOverlay();
  renderApp();
  await loadBootstrap({ initial: true });
}
