// Small DOM-free helpers: escaping, our own line-icon set, and the spark mascot.

export function esc(value) {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

const ICONS = {
  spark: '<path d="M12 2.6c.7 4.8 2.7 6.8 7.4 7.4-4.7.7-6.7 2.7-7.4 7.4-.7-4.7-2.7-6.7-7.4-7.4 4.7-.6 6.7-2.6 7.4-7.4Z" fill="currentColor" stroke="none"/><path d="M18.6 15.6c.3 2 1.1 2.8 3.1 3.1-2 .3-2.8 1.1-3.1 3.1-.3-2-1.1-2.8-3.1-3.1 2-.3 2.8-1.1 3.1-3.1Z" fill="currentColor" stroke="none" opacity=".72"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  power: '<path d="M12 3v8"/><path d="M6.3 7.3a8 8 0 1 0 11.4 0"/>',
  history: '<path d="M4 12a8 8 0 1 0 2.3-5.6"/><path d="M4 5v4h4"/><path d="M12 8v4l2.5 1.8"/>',
  settings: '<path d="M12 2.9 13.8 5l2.6-.6.8 2.5 2.6.8-.6 2.6L21.1 12l-1.9 1.7.6 2.6-2.6.8-.8 2.5-2.6-.6L12 21.1l-1.8-2.1-2.6.6-.8-2.5-2.6-.8.6-2.6L2.9 12l1.9-1.7-.6-2.6 2.6-.8.8-2.5 2.6.6L12 2.9Z"/><circle cx="12" cy="12" r="3"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  'chevron-right': '<path d="m9 6 6 6-6 6"/>',
  'arrow-up': '<path d="M12 19V5M6 11l6-6 6 6"/>',
  'arrow-down': '<path d="M12 5v14M6 13l6 6 6-6"/>',
  'arrow-left': '<path d="M19 12H5M11 6l-6 6 6 6"/>',
  'arrow-right': '<path d="M5 12h14M13 6l6 6-6 6"/>',
  mic: '<rect x="9" y="3.5" width="6" height="10" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M9 21h6"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2.2" fill="currentColor" stroke="none"/>',
  play: '<path d="M8 5.5v13l10-6.5-10-6.5Z" fill="currentColor" stroke="none"/>',
  copy: '<rect x="8" y="8" width="11" height="11" rx="2.5"/><path d="M16 8V6.5A2.5 2.5 0 0 0 13.5 4h-7A2.5 2.5 0 0 0 4 6.5v7A2.5 2.5 0 0 0 6.5 16H8"/>',
  trash: '<path d="M5 7h14M9 7V5h6v2M7 7l1 12h8l1-12M10 11v5M14 11v5"/>',
  pencil: '<path d="M4.5 19.5l1-4.2L15.8 5a2.1 2.1 0 0 1 3 3L8.5 18.3l-4 1.2Z"/><path d="M13.8 7l3 3"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>',
  check: '<path d="m5 12.5 4.3 4.3L19 7"/>',
  alert: '<path d="M12 4 3.5 19h17L12 4Z"/><path d="M12 9.5v4M12 16.5v.2"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 7.8v.2"/>',
  key: '<circle cx="8" cy="14" r="3.5"/><path d="m10.6 11.4 8-8M16 6l2.3 2.3M13.8 8.2l2 2"/>',
  user: '<circle cx="12" cy="8" r="3.5"/><path d="M5 20c.6-3.6 3.2-5.5 7-5.5s6.4 1.9 7 5.5"/>',
  mail: '<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="m4.5 7 7.5 6 7.5-6"/>',
  code: '<path d="m9 8-4 4 4 4M15 8l4 4-4 4M13.5 5l-3 14"/>',
  bolt: '<path d="M13 3 5.5 13.5H11L10 21l8-11h-5.5L13 3Z"/>',
  memory: '<path d="M6.5 4h11A1.5 1.5 0 0 1 19 5.5V20l-7-3.8L5 20V5.5A1.5 1.5 0 0 1 6.5 4Z"/><path d="M8.5 8.5h7M8.5 12h4.5"/>',
  compass: '<circle cx="12" cy="12" r="8.5"/><path d="m15.2 8.8-1.8 4.6-4.6 1.8 1.8-4.6 4.6-1.8Z"/>',
  palette: '<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.3 0 2-.8 2-1.8 0-1.2-.8-1.7-.8-2.6 0-.8.6-1.4 1.6-1.4h1.7A4 4 0 0 0 20.5 11c0-4.2-3.8-7.5-8.5-7.5Z"/><circle cx="8" cy="10" r=".9" fill="currentColor" stroke="none"/><circle cx="11" cy="7.5" r=".9" fill="currentColor" stroke="none"/><circle cx="15" cy="8.5" r=".9" fill="currentColor" stroke="none"/>',
  message: '<path d="M4.5 6.5A2.5 2.5 0 0 1 7 4h10a2.5 2.5 0 0 1 2.5 2.5v7A2.5 2.5 0 0 1 17 16h-6.5L6 19.5V16h.5A2 2 0 0 1 4.5 14V6.5Z"/>',
  sliders: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/>',
  headphones: '<path d="M4.5 14v-2a7.5 7.5 0 0 1 15 0v2"/><rect x="4" y="13" width="4" height="6" rx="2"/><rect x="16" y="13" width="4" height="6" rx="2"/>',
  shield: '<path d="M12 3.5 19 6v5.2c0 4.3-2.8 7.4-7 9.3-4.2-1.9-7-5-7-9.3V6l7-2.5Z"/><path d="m9 12 2.2 2.2L15 10.5"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.8v2.2M12 19v2.2M2.8 12H5M19 12h2.2M5.5 5.5 7.1 7.1M16.9 16.9l1.6 1.6M18.5 5.5l-1.6 1.6M7.1 16.9l-1.6 1.6"/>',
  moon: '<path d="M19.5 14.2A8 8 0 0 1 9.8 4.5 8.3 8.3 0 1 0 19.5 14.2Z"/>',
  monitor: '<rect x="3.5" y="4.5" width="17" height="11.5" rx="2.5"/><path d="M9 20h6M12 16v4"/>',
  globe: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.6 2.5 3.8 5.3 3.8 8.5s-1.2 6-3.8 8.5c-2.6-2.5-3.8-5.3-3.8-8.5s1.2-6 3.8-8.5Z"/>',
  timer: '<circle cx="12" cy="13.5" r="7.2"/><path d="M12 9.8v3.7l2.4 1.7M9.5 3.5h5M12 3.5v2.8"/>',
  bell: '<path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 1.5h-14l1.5-1.5Z"/><path d="M10 20.2a2.2 2.2 0 0 0 4 0M12 4V2.8"/>',
  list: '<path d="M8.5 7h11M8.5 12h11M8.5 17h11M4.5 7h.2M4.5 12h.2M4.5 17h.2"/>',
  refresh: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4.2h-4.2"/>',
  download: '<path d="M12 4v11M7.5 11.2 12 15.7l4.5-4.5M5 19.5h14"/>',
  external: '<path d="M13.5 5H19v5.5M19 5l-8 8M10 6H6.5A2.5 2.5 0 0 0 4 8.5v9A2.5 2.5 0 0 0 6.5 20h9a2.5 2.5 0 0 0 2.5-2.5V14"/>',
  volume: '<path d="M4.5 9.5h3l4-3.5v12l-4-3.5h-3z"/><path d="M15 9a4.3 4.3 0 0 1 0 6M17.7 6.6a7.8 7.8 0 0 1 0 10.8"/>',
  lock: '<rect x="5" y="10.5" width="14" height="9.5" rx="2.5"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5M12 14.5v2"/>',
  'cloud-off': '<path d="M4 4l16 16M8 7.2A6 6 0 0 1 18.3 11 4 4 0 0 1 19 18.6M6.2 9.2A4.3 4.3 0 0 0 7 17.7h8.5"/>',
  smile: '<circle cx="12" cy="12" r="8.5"/><path d="M8.5 14.3c.9 1.2 2 1.8 3.5 1.8s2.6-.6 3.5-1.8M9 9.5v.2M15 9.5v.2"/>',
  spark2: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v9M7.5 12h9"/>',
  palette2: '<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.3 0 2-.8 2-1.8 0-1.2-.8-1.7-.8-2.6 0-.8.6-1.4 1.6-1.4h1.7A4 4 0 0 0 20.5 11c0-4.2-3.8-7.5-8.5-7.5Z"/>',
};

export function icon(name, size = 18, extraClass = '') {
  const body = ICONS[name] || ICONS.spark;
  return `<svg class="icon ${extraClass}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;
}

let brandSeq = 0;

/**
 * Qwark logo mark: a chat bubble with a symmetric four-point spark cut out of
 * it, on a cream glass tile with a soft pink → coral → peach → gold gradient and
 * a plum drop shadow (the gentle RustonOS sunset palette). Vector twin of
 * icons/*.png (see replica/scripts/make_icons.py): same geometry, gradients,
 * gloss, shadow and rim. Gradient/mask ids are unique per instance.
 */
export function brandMark(size = 'md') {
  brandSeq += 1;
  const id = `bm${brandSeq}`;
  // bubble: rounded rect 6.4,7.04 51.2x46.08 rx 15.04 + tail; spark cut-out centred at 32,29.76, R 15.04.
  const bubble = `M21.44 7.04h21.12a15.04 15.04 0 0 1 15.04 15.04v16a15.04 15.04 0 0 1-15.04 15.04H21.44a15.04 15.04 0 0 1-15.04-15.04v-16A15.04 15.04 0 0 1 21.44 7.04Z`;
  const tail = `M18.24 49.28 28.16 51.2 11.2 60.8Z`;
  const spark = `M32 14.72Q33.914 27.846 47.04 29.76Q33.914 31.674 32 44.8Q30.086 31.674 16.96 29.76Q30.086 27.846 32 14.72Z`;
  return `<span class="brand-mark brand-mark--${size}"><svg class="brand-logo" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
  <defs>
    <linearGradient id="${id}-tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFAF4"/><stop offset=".55" stop-color="#FFECDE"/><stop offset="1" stop-color="#FFD6C4"/></linearGradient>
    <radialGradient id="${id}-haze" cx=".5" cy=".56" r=".62"><stop offset="0" stop-color="#FF5A78" stop-opacity=".2"/><stop offset=".55" stop-color="#FF9A58" stop-opacity=".1"/><stop offset="1" stop-color="#FFB36A" stop-opacity="0"/></radialGradient>
    <linearGradient id="${id}-fill" gradientUnits="userSpaceOnUse" x1="14.22" y1="7.04" x2="48.07" y2="61.96"><stop offset="0" stop-color="#FF4694"/><stop offset=".3" stop-color="#FF607C"/><stop offset=".56" stop-color="#FF8064"/><stop offset=".8" stop-color="#FFA670"/><stop offset="1" stop-color="#FFD090"/></linearGradient>
    <linearGradient id="${id}-gloss" gradientUnits="userSpaceOnUse" x1="0" y1="7.04" x2="0" y2="55.42"><stop offset="0" stop-color="#fff" stop-opacity=".24"/><stop offset=".5" stop-color="#fff" stop-opacity=".07"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
    <filter id="${id}-shadow" x="-25%" y="-25%" width="150%" height="160%"><feGaussianBlur stdDeviation="1.28"/></filter>
    <mask id="${id}-cut" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64">
      <rect width="64" height="64" fill="#000"/>
      <path d="${bubble}" fill="#fff"/>
      <path d="${tail}" fill="#fff"/>
      <path d="${spark}" fill="#000"/>
    </mask>
  </defs>
  <rect width="64" height="64" rx="14.4" fill="url(#${id}-tile)"/>
  <rect width="64" height="64" rx="14.4" fill="url(#${id}-haze)"/>
  <g transform="translate(0 1.54)" opacity=".59" filter="url(#${id}-shadow)"><g mask="url(#${id}-cut)"><path d="${bubble}" fill="#70304E"/><path d="${tail}" fill="#70304E"/></g></g>
  <g mask="url(#${id}-cut)"><path d="${bubble}" fill="url(#${id}-fill)"/><path d="${tail}" fill="url(#${id}-fill)"/><rect x="6.4" y="7.04" width="51.2" height="48.38" fill="url(#${id}-gloss)"/></g>
  <rect x="1.024" y="1.024" width="61.952" height="61.952" rx="13.9" fill="none" stroke="#784652" stroke-opacity=".18" stroke-width=".512"/>
</svg></span>`;
}

let mascotSeq = 0;

/** Our own "spark" mascot: a small bioluminescent drop with a star antenna. */
export function mascotSvg(state = 'idle', sizeClass = '') {
  mascotSeq += 1;
  const id = mascotSeq;
  const safeState = ['idle', 'listening', 'thinking', 'speaking', 'rest'].includes(state) ? state : 'idle';
  return `<span class="mascot mascot--${safeState} ${sizeClass}" data-state="${safeState}" aria-hidden="true">
  <svg class="mascot-svg" viewBox="0 0 96 96" focusable="false">
    <defs>
      <radialGradient id="mbody${id}" cx="36%" cy="22%" r="86%">
        <stop offset="0%" stop-color="var(--mascot-body-b)"/>
        <stop offset="100%" stop-color="var(--mascot-body-a)"/>
      </radialGradient>
      <radialGradient id="mglow${id}" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="var(--mascot-glow)"/>
        <stop offset="100%" stop-color="var(--mascot-glow)" stop-opacity="0"/>
      </radialGradient>
    </defs>
    <circle class="mascot-glow" cx="48" cy="50" r="46" fill="url(#mglow${id})"/>
    <g class="mascot-rings">
      <circle cx="48" cy="52" r="33" fill="none" stroke="var(--mascot-body-b)" stroke-width="2" opacity=".55"/>
      <circle cx="48" cy="52" r="41" fill="none" stroke="var(--mascot-body-b)" stroke-width="1.5" opacity=".34"/>
    </g>
    <g class="mascot-creature">
      <path class="mascot-antenna" d="M48 17 C 47 10, 54 6, 60 9" fill="none" stroke="var(--mascot-spark)" stroke-width="3.6" stroke-linecap="round"/>
      <circle class="mascot-antenna-tip" cx="61" cy="9.5" r="3.2" fill="var(--mascot-spark)"/>
      <path class="mascot-body" d="M48 16 C 65 16, 80 29, 80 48 C 80 68, 66 83, 48 83 C 30 83, 16 68, 16 48 C 16 29, 31 16, 48 16 Z" fill="url(#mbody${id})"/>
      <path class="mascot-shine" d="M28 37 C 32 27, 42 22, 53 22 C 43 26, 36 32, 33 42 Z" fill="var(--mascot-belly)" opacity=".42"/>
      <ellipse class="mascot-cheek" cx="28.5" cy="57" rx="5" ry="3.1" fill="var(--mascot-cheek)" opacity=".76"/>
      <ellipse class="mascot-cheek" cx="67.5" cy="57" rx="5" ry="3.1" fill="var(--mascot-cheek)" opacity=".76"/>
      <g class="mascot-eyes">
        <ellipse cx="37" cy="49" rx="4.4" ry="5.6" fill="var(--mascot-ink)"/>
        <circle cx="38.6" cy="47" r="1.5" fill="var(--mascot-belly)"/>
        <ellipse cx="59" cy="49" rx="4.4" ry="5.6" fill="var(--mascot-ink)"/>
        <circle cx="60.6" cy="47" r="1.5" fill="var(--mascot-belly)"/>
      </g>
      <g class="mascot-dots">
        <circle cx="37" cy="46" r="3.6" fill="var(--mascot-ink)"/>
        <circle cx="48" cy="41" r="3.6" fill="var(--mascot-ink)"/>
        <circle cx="59" cy="46" r="3.6" fill="var(--mascot-ink)"/>
      </g>
      <g class="mascot-bars">
        <rect x="37.5" y="49" width="4.4" height="11" rx="2.2" fill="var(--mascot-ink)"/>
        <rect x="45.8" y="43" width="4.4" height="17" rx="2.2" fill="var(--mascot-ink)"/>
        <rect x="54.1" y="46.5" width="4.4" height="13.5" rx="2.2" fill="var(--mascot-ink)"/>
      </g>
      <path class="mascot-mouth" d="M43.5 60 Q48 64.5 52.5 60" fill="none" stroke="var(--mascot-ink)" stroke-width="2.6" stroke-linecap="round"/>
    </g>
    <g class="mascot-orbit">
      <ellipse cx="48" cy="49" rx="43" ry="17" fill="none" stroke="var(--mascot-spark)" stroke-width="1.6" stroke-dasharray="2 8" opacity=".7" transform="rotate(-22 48 49)"/>
    </g>
  </svg>
</span>`;
}

export function clampText(text, max = 80) {
  const value = String(text ?? '').trim();
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
}

/** Trigger a client-side download for a JSON-serialisable object. */
export function downloadJson(filename, data) {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.rel = 'noopener';
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 2000);
}
