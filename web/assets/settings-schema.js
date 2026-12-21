// Settings sections, groups and items. The renderer in app.js turns each item
// into a row or a custom block; search flattens the same structure.

import { LANGUAGES, t } from './i18n.js';

const opts = (prefix, values) => values.map((value) => ({ value, labelKey: `${prefix}.${value}` }));

const STATIC_OPTIONS = {
  address: opts('opt.address', ['neutral', 'name', 'ty', 'vy', 'custom']),
  greeting: opts('opt.greeting', ['always', 'once_day', 'first', 'never']),
  empathy: opts('opt.empathy', ['high', 'medium', 'off']),
  humor: opts('opt.humor', ['light', 'none', 'more']),
  brevity: opts('opt.brevity', ['short', 'medium', 'detailed']),
  theme: opts('opt.theme', ['system', 'light', 'dark']),
  textSize: opts('opt.size', ['small', 'medium', 'large']),
  collapse: [
    { value: 0, labelKey: 'opt.collapse.never' },
    { value: 15, labelKey: 'opt.collapse.15' },
    { value: 30, labelKey: 'opt.collapse.30' },
    { value: 60, labelKey: 'opt.collapse.60' },
    { value: 120, labelKey: 'opt.collapse.120' },
  ],
};

export function getOptions(item, { settings, voices }) {
  const languageOptions = LANGUAGES.map((lang) => ({ value: lang.code, label: lang.native }));
  if (item.options === 'languages') return languageOptions;
  if (item.options === 'autoLanguages') return [{ value: 'auto', label: t('opt.lang.auto') }, ...languageOptions];
  if (item.options === 'autoRecognition') return [{ value: 'auto', label: t('opt.lang.autoRec') }, ...languageOptions];
  if (item.options === 'voices') {
    const lang = settings['speech.voice_language'] || 'ru';
    return (voices || []).filter((v) => v.language === lang).map((v) => ({ value: v.id, label: v.name }));
  }
  return (STATIC_OPTIONS[item.options] || []).map((option) => ({
    value: option.value,
    label: option.labelKey ? t(option.labelKey) : option.label,
  }));
}

export function optionLabel(item, value, ctx) {
  return getOptions(item, ctx).find((option) => option.value === value)?.label || '';
}

export const SECTIONS = [
  {
    id: 'communication',
    icon: 'message',
    titleKey: 'sec.communication',
    descKey: 'sec.desc.communication',
    groups: [
      {
        items: [
          {
            type: 'text', key: 'persona.user_name', labelKey: 'label.user_name',
            hintKey: 'label.user_name.hint', placeholderKey: 'label.user_name.ph', maxlength: 80, autocomplete: 'name',
          },
        ],
      },
      {
        titleKey: 'group.persona',
        items: [
          { type: 'select', key: 'persona.address', labelKey: 'label.address', hintKey: 'label.address.hint', options: 'address' },
          {
            type: 'text', key: 'persona.address_custom', labelKey: 'label.address_custom',
            hintKey: 'label.address_custom.hint', placeholderKey: 'label.address_custom.ph', maxlength: 80,
            visibleWhen: { key: 'persona.address', equals: 'custom' },
          },
        ],
      },
      {
        titleKey: 'group.style',
        items: [
          { type: 'select', key: 'persona.greeting_policy', labelKey: 'label.greeting_policy', hintKey: 'label.greeting_policy.hint', options: 'greeting' },
          { type: 'select', key: 'persona.empathy', labelKey: 'label.empathy', hintKey: 'label.empathy.hint', options: 'empathy' },
          { type: 'select', key: 'persona.humor', labelKey: 'label.humor', hintKey: 'label.humor.hint', options: 'humor' },
          { type: 'select', key: 'persona.brevity', labelKey: 'label.brevity', hintKey: 'label.brevity.hint', options: 'brevity' },
          { type: 'textarea', key: 'persona.extra', labelKey: 'label.extra', hintKey: 'label.extra.hint', placeholderKey: 'label.extra.ph', maxlength: 800, rows: 4 },
        ],
      },
    ],
  },
  {
    id: 'appearance',
    icon: 'palette',
    titleKey: 'sec.appearance',
    descKey: 'sec.desc.appearance',
    groups: [
      {
        titleKey: 'group.look',
        items: [
          { type: 'select', key: 'ui.theme', labelKey: 'label.theme', hintKey: 'label.theme.hint', options: 'theme' },
          { type: 'select', key: 'ui.interface_language', labelKey: 'label.interface_language', hintKey: 'label.interface_language.hint', options: 'languages' },
          { type: 'select', key: 'ui.text_size', labelKey: 'label.text_size', hintKey: 'label.text_size.hint', options: 'textSize' },
        ],
      },
      {
        titleKey: 'group.panel',
        items: [
          { type: 'toggle', key: 'ui.power_save', labelKey: 'label.power_save', hintKey: 'label.power_save.hint' },
          { type: 'select', key: 'ui.collapse_timer', labelKey: 'label.collapse_timer', hintKey: 'label.collapse_timer.hint', options: 'collapse' },
          { type: 'info', labelKey: 'info.appearance.title', bodyKey: 'info.appearance.body' },
        ],
      },
    ],
  },
  {
    id: 'speech',
    icon: 'sliders',
    titleKey: 'sec.speech',
    descKey: 'sec.desc.speech',
    groups: [
      {
        titleKey: 'group.langs',
        items: [
          { type: 'select', key: 'speech.comm_language', labelKey: 'label.comm_language', hintKey: 'label.comm_language.hint', options: 'autoLanguages' },
          { type: 'select', key: 'speech.recognition_language', labelKey: 'label.recognition_language', hintKey: 'label.recognition_language.hint', options: 'autoRecognition' },
          { type: 'select', key: 'speech.voice_language', labelKey: 'label.voice_language', hintKey: 'label.voice_language.hint', options: 'languages' },
          { type: 'select', key: 'speech.voice', labelKey: 'label.voice', hintKey: 'label.voice.hint', options: 'voices' },
        ],
      },
      {
        titleKey: 'group.voice',
        items: [
          { type: 'info', labelKey: 'info.voiceNote.title', bodyKey: 'info.voiceNote.body' },
          { type: 'range', key: 'speech.volume', labelKey: 'label.volume', hintKey: null, min: 0, max: 100, step: 5, unit: '%' },
          { type: 'toggle', key: 'speech.muted', labelKey: 'label.muted', hintKey: 'label.muted.hint' },
          { type: 'toggle', key: 'speech.chime', labelKey: 'label.chime', hintKey: 'label.chime.hint' },
        ],
      },
      {
        titleKey: 'group.browser',
        items: [
          { type: 'info', labelKey: 'info.hotkey.title', bodyKey: 'info.hotkey.body' },
          { type: 'info', labelKey: 'info.browserSpeech.title', bodyKey: 'info.browserSpeech.body' },
        ],
      },
    ],
  },
  {
    id: 'voices',
    icon: 'headphones',
    titleKey: 'sec.voices',
    descKey: 'sec.desc.voices',
    groups: [
      {
        items: [
          { type: 'custom', id: 'voices', labelKey: 'voices.builtin.title', searchExtra: 'voices' },
        ],
      },
    ],
  },
  {
    id: 'models',
    icon: 'key',
    titleKey: 'sec.models',
    descKey: 'sec.desc.models',
    groups: [
      {
        items: [
          { type: 'custom', id: 'keys', labelKey: 'models.keys.title', searchExtra: 'keys' },
        ],
      },
    ],
  },
  {
    id: 'account',
    icon: 'shield',
    titleKey: 'sec.account',
    descKey: 'sec.desc.account',
    groups: [
      {
        items: [
          { type: 'custom', id: 'account', labelKey: 'account.local.title', searchExtra: 'account' },
        ],
      },
    ],
  },
  {
    id: 'integrations',
    icon: 'code',
    titleKey: 'sec.integrations',
    descKey: 'sec.desc.integrations',
    groups: [
      {
        items: [
          { type: 'custom', id: 'github', labelKey: 'github.title', searchExtra: 'github' },
          { type: 'custom', id: 'mail', labelKey: 'mail.title', searchExtra: 'mail' },
        ],
      },
    ],
  },
  {
    id: 'automation',
    icon: 'bolt',
    titleKey: 'sec.automation',
    descKey: 'sec.desc.automation',
    groups: [
      {
        items: [
          { type: 'custom', id: 'autostart', labelKey: 'autostart.title', searchExtra: 'autostart' },
        ],
      },
      {
        items: [
          { type: 'toggle', key: 'auto.power_actions', labelKey: 'label.power_actions', hintKey: 'label.power_actions.hint' },
          { type: 'info', labelKey: 'info.automation.title', bodyKey: 'info.automation.body' },
        ],
      },
      {
        items: [
          { type: 'custom', id: 'schedules', labelKey: 'auto.schedules.title', searchExtra: 'schedules' },
        ],
      },
    ],
  },
  {
    id: 'memory',
    icon: 'memory',
    titleKey: 'sec.memory',
    descKey: 'sec.desc.memory',
    groups: [
      {
        items: [
          { type: 'custom', id: 'memory', labelKey: 'memory.title', searchExtra: 'memories' },
        ],
      },
    ],
  },
  {
    id: 'about',
    icon: 'compass',
    titleKey: 'sec.about',
    descKey: 'sec.desc.about',
    groups: [
      {
        items: [
          { type: 'custom', id: 'about', labelKey: 'about.storageTitle', searchExtra: 'about' },
        ],
      },
    ],
  },
];

export const SECTION_IDS = SECTIONS.map((section) => section.id);

export function isItemVisible(item, settings) {
  if (!item.visibleWhen) return true;
  return settings[item.visibleWhen.key] === item.visibleWhen.equals;
}

export function sectionById(id) {
  return SECTIONS.find((section) => section.id === id) || SECTIONS[0];
}

const EXTRA_SEARCH = {
  account: () => [t('account.deviceId'), t('account.mode'), t('account.status'), t('account.cloud.title'), t('account.cloud.body'), 'Supabase', 'sync', 'синхронизация'].join(' '),
  mail: () => [t('mail.title'), t('mail.badge'), t('mail.body'), 'IMAP', 'SMTP', 'почта', 'email'].join(' '),
  github: () => [t('github.tokenLabel'), t('github.repoLabel'), t('github.test'), t('github.remove'), 'token', 'токен', 'репозиторий', 'issue'].join(' '),
  keys: () => [t('models.keys.hint'), t('models.key.save'), t('models.key.test'), t('models.local.title'), 'API', 'ключ', 'key'].join(' '),
  autostart: () => [t('autostart.title'), t('autostart.hint'), t('autostart.label'), 'Windows', 'автозапуск', 'autostart', 'startup', 'login'].join(' '),
  voices: () => [t('voices.builtin.hint'), t('voices.current'), t('voices.custom.title'), 'Mira', 'Orion', 'Rowan', 'Wren', 'голос', 'voice'].join(' '),
  memories: () => [t('memory.hint'), t('memory.addLabel'), t('memory.export'), t('memory.clear'), 'факт', 'память', 'экспорт', 'memory', 'export'].join(' '),
  schedules: () => [t('auto.schedules.hint'), t('auto.schedules.empty'), t('auto.schedules.title'), 'таймер', 'будильник', 'напоминание', 'timer', 'alarm', 'reminder'].join(' '),
  about: () => [t('about.version'), t('about.dataDir'), t('about.database'), t('about.secrets'), t('about.onboarding'), 'Rust', 'SQLite', 'версия', 'about'].join(' '),
};

/** Text used to match an item against the settings search query. */
export function itemSearchText(item, section, ctx) {
  if (item.type === 'custom') {
    const dynamic = item.searchExtra && EXTRA_SEARCH[item.searchExtra] ? EXTRA_SEARCH[item.searchExtra]() : '';
    return [t(item.labelKey), dynamic].join(' ');
  }
  const parts = [t(item.labelKey)];
  if (item.hintKey) parts.push(t(item.hintKey));
  if (item.bodyKey) parts.push(t(item.bodyKey));
  if (item.options) {
    for (const option of getOptions(item, ctx)) parts.push(option.label);
  }
  if (section && section.titleKey) parts.push(t(section.titleKey));
  return parts.join(' ');
}
