import { fieldName, FIELD_BEHAVIORS, FIELD_FORMS, FIELD_TEXTURES, mountField } from './field.mjs'
import { EASE_OUT, pinFrame } from './motion.mjs'
import { cancelSpringTask, runSprings, snapSpring, spring, stepSpring, tuneSpring } from './springs.mjs'

/**
 * Manaburn design controls and consumer runtime.
 * Single source of truth for colors, expressive accents, typography, spacing,
 * shape (sharp through pill), press depth, spring physics, living field
 * behavior, dot spacing/size, named product identities, CSS/JSON export, and
 * zero-copy surface mounting. Pure helpers work without a DOM; runtime helpers
 * use constructed stylesheets and WAAPI (strict-CSP safe).
 */

// ---- Color math ------------------------------------------------------------
const HEX = /^#?([0-9a-f]{6})$/i
export const hex = (value) => {
  const m = HEX.exec(String(value ?? ''))
  return m ? `#${m[1].toUpperCase()}` : undefined
}
const channels = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16))
const toHex = (rgb) => `#${rgb.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0')).join('').toUpperCase()}`

export function luminance(h) {
  const c = channels(h).map((v) => v / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m)
  return (x + 0.05) / (y + 0.05)
}
/** `a` mixed toward `b` by `t` (0-1), in sRGB like CSS color-mix. */
export function mix(a, b, t) {
  const [p, q] = [channels(a), channels(b)]
  return toHex(p.map((v, i) => v + (q[i] - v) * t))
}
/** Small-text accent: keeps `accent` when >= 4.5:1, otherwise steps toward `ink` until >= 4.5:1. */
export function textAccent(accent, backgrounds, ink) {
  for (let t = 0; t <= 1.0001; t += 0.02) {
    const c = mix(accent, ink, t)
    if (backgrounds.every((bg) => contrast(c, bg) >= 4.5)) return c
  }
  return ink
}

// ---- Expressive accents (12 WCAG-verified editorial pairs) -----------------
// `light`/`dark` drive marks, rules, focus and display type (>= 3:1);
// `text` carries the same hue at >= 4.5:1 on both paper and slate.
/** Built-in stylistic registers. Set one with data-register on the root or an .mb wrapper. */
export const REGISTERS = Object.freeze({
  'editorial-ink': Object.freeze({ label: 'Editorial ink', description: 'Archival paper, slate, Instrument Serif display, vermilion and round pills. The default.' }),
  instrument: Object.freeze({ label: 'Instrument', description: 'Vivid, high-contrast carbon and stone, cobalt accent, IBM Plex Sans 600 display and sharp corners.' }),
})

export const ACCENTS = Object.freeze({
  vermilion: Object.freeze({ label: 'Vermilion', light: '#D23F1E', dark: '#E85B3A', text: Object.freeze(['#BB381B', '#E85B3A']) }),
  ultramarine: Object.freeze({ label: 'Ultramarine', light: '#2F4FC4', dark: '#7EA2FF', text: Object.freeze(['#2F4FC4', '#7EA2FF']) }),
  moss: Object.freeze({ label: 'Moss', light: '#4A6A26', dark: '#9CBF6A', text: Object.freeze(['#4A6A26', '#9CBF6A']) }),
  ochre: Object.freeze({ label: 'Ochre', light: '#946500', dark: '#E0A93B', text: Object.freeze(['#8A5E00', '#E0A93B']) }),
  plum: Object.freeze({ label: 'Plum', light: '#8A3A78', dark: '#D98CC6', text: Object.freeze(['#8A3A78', '#D98CC6']) }),
  cobalt: Object.freeze({ label: 'Cobalt', light: '#0B63B8', dark: '#5EB5FF', text: Object.freeze(['#0B5CA8', '#5EB5FF']) }),
  teal: Object.freeze({ label: 'Teal', light: '#0E6E6B', dark: '#4AC7BE', text: Object.freeze(['#0D6663', '#4AC7BE']) }),
  jade: Object.freeze({ label: 'Jade', light: '#167048', dark: '#54CF95', text: Object.freeze(['#146642', '#54CF95']) }),
  amber: Object.freeze({ label: 'Amber', light: '#B54F07', dark: '#F59542', text: Object.freeze(['#A34605', '#F59542']) }),
  crimson: Object.freeze({ label: 'Crimson', light: '#B81D3D', dark: '#FF6B84', text: Object.freeze(['#AD1B39', '#FF6B84']) }),
  indigo: Object.freeze({ label: 'Indigo', light: '#523CC9', dark: '#A28FFF', text: Object.freeze(['#4E38C2', '#A28FFF']) }),
  graphite: Object.freeze({ label: 'Graphite', light: '#4B525C', dark: '#B4BCC7', text: Object.freeze(['#4B525C', '#B4BCC7']) }),
})

export const FACES = Object.freeze({
  serif: Object.freeze({ label: 'Instrument Serif', css: "'Instrument Serif', serif", weights: Object.freeze([400]) }),
  sans: Object.freeze({ label: 'IBM Plex Sans', css: "'IBM Plex Sans', sans-serif", weights: Object.freeze([400, 500, 600]) }),
  mono: Object.freeze({ label: 'IBM Plex Mono', css: "'IBM Plex Mono', monospace", weights: Object.freeze([400, 500]) }),
})
export const ROLES = Object.freeze({ display: 'Display', body: 'Body', meta: 'Metadata' })
export const GROUPS = Object.freeze({
  color: 'Color', type: 'Type', space: 'Space', buttons: 'Buttons and motion', field: 'Field',
})
export const TEXTURES = Object.freeze({ halftone: 'Halftone', dots: 'Dots', hatch: 'Hatch', still: 'Still', off: 'Off' })
export const FORMS = Object.freeze({
  auto: 'Page',
  ...Object.fromEntries(FIELD_FORMS.map((id) => [id, FIELD_BEHAVIORS[id].label])),
})

// ---- Schema & defaults -----------------------------------------------------
const range = (group, label, min, max, step, unit, extra = {}) => ({ group, label, kind: 'range', min, max, step, unit, ...extra })
const choice = (group, label, values, extra = {}) => ({ group, label, kind: 'choice', values, ...extra })
const color = (group, label, theme, extra = {}) => ({ group, label, kind: 'color', theme, ...extra })

const schema = {
  canvasL: color('color', 'Canvas', 'light'), canvasD: color('color', 'Canvas', 'dark'),
  surfaceL: color('color', 'Surface', 'light'), surfaceD: color('color', 'Surface', 'dark'),
  textL: color('color', 'Text', 'light'), textD: color('color', 'Text', 'dark'),
  accentL: color('color', 'Accent', 'light'), accentD: color('color', 'Accent', 'dark'),
  lineL: color('color', 'Divider', 'light'), lineD: color('color', 'Divider', 'dark'),
  lineAlphaL: range('color', 'Divider strength', 4, 60, 1, '%', { theme: 'light' }),
  lineAlphaD: range('color', 'Divider strength', 4, 60, 1, '%', { theme: 'dark' }),
}
for (const [role, label] of Object.entries(ROLES)) {
  const leading = { display: [80, 130], body: [120, 200], meta: [110, 200] }[role]
  const tracking = { display: [-40, 40], body: [-20, 40], meta: [-20, 80] }[role]
  Object.assign(schema, {
    [`${role}Face`]: choice('type', `${label} face`, Object.keys(FACES), { role, labels: Object.fromEntries(Object.entries(FACES).map(([k, f]) => [k, f.label])) }),
    [`${role}Size`]: range('type', `${label} size`, 70, 160, 5, '%', { role }),
    [`${role}Weight`]: choice('type', `${label} weight`, [400, 500, 600], { role, numeric: true }),
    [`${role}Leading`]: range('type', `${label} leading`, leading[0], leading[1], 1, '×', { role, scale: 100 }),
    [`${role}Tracking`]: range('type', `${label} tracking`, tracking[0], tracking[1], 1, 'em', { role, scale: 1000 }),
  })
}
Object.assign(schema, {
  measure: range('space', 'Reading width', 40, 96, 1, 'ch'),
  margin: range('space', 'Page margins', 50, 200, 5, '%'),
  gap: range('space', 'Gaps', 50, 200, 5, '%'),
  pad: range('space', 'Padding', 8, 48, 1, 'px'),
  row: range('space', 'Row height', 32, 72, 1, 'px'),
  radius: range('space', 'Corner radius', 0, 32, 1, 'px'),
  stroke: range('space', 'Stroke', 0, 3, 0.5, 'px'),
  elevation: range('space', 'Elevation', 0, 3, 1, ''),
  button: range('buttons', 'Button shape', 0, 25, 1, 'px'),
  size: range('buttons', 'Button size', 44, 60, 1, 'px'),
  press: range('buttons', 'Press depth', 0, 10, 0.5, '%'),
  timing: range('buttons', 'Transition', 0, 400, 10, 'ms'),
  stiffness: range('buttons', 'Spring stiffness', 40, 900, 10, 'k'),
  damping: range('buttons', 'Spring damping', 10, 150, 1, 'ζ', { scale: 100 }),
  texture: choice('field', 'Background', [...FIELD_TEXTURES], { labels: TEXTURES }),
  form: choice('field', 'Behavior', ['auto', ...FIELD_FORMS], { labels: FORMS }),
  cell: range('field', 'Dot spacing', 2, 8, 0.5, 'px'),
  dot: range('field', 'Dot size', 40, 100, 5, '%'),
  count: range('field', 'Moving forms', 2, 10, 1, ''),
  speed: range('field', 'Speed', 0, 300, 10, '%'),
  balance: range('field', 'Ink and accent', -100, 100, 5, ''),
  intensity: range('field', 'Intensity', 0, 100, 5, '%'),
  calm: range('field', 'Quiet area', 0, 96, 4, 'px'),
  lens: range('field', 'Lens strength', 0, 200, 10, '%'),
  lensReach: range('field', 'Lens reach', 50, 250, 10, '%'),
  ripple: range('field', 'Ripple strength', 0, 200, 10, '%'),
  rippleReach: range('field', 'Ripple reach', 50, 250, 10, '%'),
})
export const SCHEMA = Object.freeze(schema)
export const KEYS = Object.freeze(Object.keys(SCHEMA))

export const DEFAULTS = Object.freeze({
  canvasL: '#ECE7DB', canvasD: '#0E1115', surfaceL: '#F3EFE5', surfaceD: '#13171C',
  textL: '#1B1A16', textD: '#ECE8DE', accentL: '#D23F1E', accentD: '#E85B3A',
  lineL: '#1B1A16', lineD: '#ECE8DE', lineAlphaL: 15, lineAlphaD: 12,
  displayFace: 'serif', displaySize: 100, displayWeight: 400, displayLeading: 96, displayTracking: -15,
  bodyFace: 'sans', bodySize: 100, bodyWeight: 400, bodyLeading: 155, bodyTracking: 0,
  metaFace: 'mono', metaSize: 100, metaWeight: 400, metaLeading: 145, metaTracking: 0,
  measure: 68, margin: 100, gap: 100, pad: 20, row: 44, radius: 16, stroke: 1, elevation: 0,
  button: 25, size: 44, press: 3, timing: 160, stiffness: 520, damping: 78,
  texture: 'halftone', form: 'auto', cell: 3, dot: 70, count: 5, speed: 60, balance: 0,
  intensity: 80, calm: 16, lens: 100, lensReach: 100, ripple: 100, rippleReach: 100,
})

// ---- Distinct consumer product identities ----------------------------------
// Two unmistakably different applications built purely from package controls.
export const IDENTITIES = Object.freeze({
  folio: Object.freeze({
    id: 'folio',
    label: 'Folio',
    subtitle: 'Botanical Currents · Pill · Serif',
    description: 'Warm linen and deep forest planes, Jade accent, Instrument Serif display, full pills, calm fluid springs and velocity-swirling Currents.',
    defaultTheme: 'light',
    mark: 'folio',
    values: Object.freeze({
      canvasL: '#F4EFE3', canvasD: '#0D1411', surfaceL: '#FAF7F0', surfaceD: '#131D19',
      textL: '#1E1B16', textD: '#EAE7DD', accentL: ACCENTS.jade.light, accentD: ACCENTS.jade.dark,
      lineL: '#1E1B16', lineD: '#EAE7DD', lineAlphaL: 13, lineAlphaD: 14,
      displayFace: 'serif', displaySize: 110, displayWeight: 400, displayLeading: 94, displayTracking: -18,
      bodyFace: 'sans', bodySize: 105, bodyWeight: 400, bodyLeading: 164, bodyTracking: 0,
      metaFace: 'mono', metaSize: 95, metaWeight: 400, metaLeading: 145, metaTracking: 10,
      measure: 62, margin: 110, gap: 115, pad: 24, row: 48, radius: 22, stroke: 1, elevation: 1,
      button: 25, size: 46, press: 2.5, timing: 220, stiffness: 250, damping: 88,
      texture: 'halftone', form: 'currents', cell: 2.5, dot: 65, count: 6, speed: 55, balance: 20,
      intensity: 85, calm: 24, lens: 130, lensReach: 120, ripple: 120, rippleReach: 120,
    }),
  }),
  instrument: Object.freeze({
    id: 'instrument',
    label: 'Instrument',
    subtitle: 'Optical Caustics · Sharp · Sans',
    description: 'Cool stone and carbon-navy planes, Cobalt accent, crisp IBM Plex Sans 600 display, razor-sharp 2px corners, deep press, snappy springs and optical Caustics.',
    defaultTheme: 'dark',
    mark: 'instrument',
    values: Object.freeze({
      canvasL: '#E8ECF0', canvasD: '#0A0D12', surfaceL: '#F4F6F9', surfaceD: '#111620',
      textL: '#11161D', textD: '#E6ECF5', accentL: ACCENTS.cobalt.light, accentD: ACCENTS.cobalt.dark,
      lineL: '#11161D', lineD: '#E6ECF5', lineAlphaL: 22, lineAlphaD: 18,
      displayFace: 'sans', displaySize: 95, displayWeight: 600, displayLeading: 100, displayTracking: -24,
      bodyFace: 'sans', bodySize: 95, bodyWeight: 400, bodyLeading: 145, bodyTracking: 0,
      metaFace: 'mono', metaSize: 100, metaWeight: 500, metaLeading: 140, metaTracking: 20,
      measure: 76, margin: 85, gap: 80, pad: 14, row: 40, radius: 2, stroke: 1.5, elevation: 0,
      button: 2, size: 44, press: 6, timing: 120, stiffness: 720, damping: 54,
      texture: 'halftone', form: 'caustics', cell: 4.5, dot: 55, count: 5, speed: 85, balance: -10,
      intensity: 90, calm: 16, lens: 140, lensReach: 110, ripple: 150, rippleReach: 110,
    }),
  }),
})

export const weightsFor = (face) => FACES[face]?.weights ?? [400]
const nearest = (list, n) => list.reduce((best, v) => (Math.abs(v - n) < Math.abs(best - n) ? v : best), list[0])

/** Coerce one value, or undefined when invalid for `key`. */
export function coerce(key, value) {
  if (key === 'form') value = fieldName(value)
  const rule = Object.hasOwn(SCHEMA, key) ? SCHEMA[key] : undefined
  if (!rule) return undefined
  if (rule.kind === 'color') return hex(value)
  if (rule.kind === 'choice') {
    const v = rule.numeric ? Number(value) : value
    return rule.values.includes(v) ? v : undefined
  }
  const n = typeof value === 'number' ? value : typeof value === 'string' && /^-?\d+(?:\.\d+)?$/.test(value) ? Number(value) : NaN
  if (!Number.isFinite(n)) return undefined
  const stepped = Math.round((n - rule.min) / rule.step) * rule.step + rule.min
  return Math.min(rule.max, Math.max(rule.min, Number(stepped.toFixed(2))))
}

/** Complete normalized design: valid values only, defaults elsewhere, and real face weights. */
export function normalize(input) {
  const design = { ...DEFAULTS }
  if (input && typeof input === 'object') {
    for (const key of KEYS) {
      const value = coerce(key, input[key])
      if (value !== undefined) design[key] = value
    }
  }
  for (const role of Object.keys(ROLES)) {
    const weights = weightsFor(design[`${role}Face`])
    design[`${role}Weight`] = nearest(weights, design[`${role}Weight`])
  }
  return design
}

export const same = (a, b) => KEYS.every((key) => a[key] === b[key])
export const changed = (design, base = DEFAULTS) => KEYS.filter((key) => design[key] !== base[key])
export const keysIn = (group) => KEYS.filter((key) => SCHEMA[key].group === group)

// ---- CSS & token generation ------------------------------------------------
const hexA = (h, pct) => `${h}${Math.round((pct / 100) * 255).toString(16).padStart(2, '0').toUpperCase()}`
const SHADOWS = ['none', '0 1px 2px #0000000f, 0 2px 8px #0000000a', '0 2px 4px #00000014, 0 8px 24px #0000000f', '0 4px 8px #0000001a, 0 18px 48px #00000024']
const SPACE = [1, 2, 3, 4, 5, 6, 8, 12]
const ms = (n) => `${Math.round(n)}ms`

export function accentText(design) {
  const preset = Object.values(ACCENTS).find((a) => a.light === design.accentL && a.dark === design.accentD)
  if (preset && design.canvasL === DEFAULTS.canvasL && design.surfaceL === DEFAULTS.surfaceL && design.canvasD === DEFAULTS.canvasD && design.surfaceD === DEFAULTS.surfaceD) return [...preset.text]
  return [
    textAccent(design.accentL, [design.canvasL, design.surfaceL], design.textL),
    textAccent(design.accentD, [design.canvasD, design.surfaceD], design.textD),
  ]
}
const pair = (design, base) => `light-dark(${design[`${base}L`]}, ${design[`${base}D`]})`

export function cssLines(design) {
  const d = normalize(design)
  const diff = new Set(changed(d))
  const any = (...keys) => keys.some((k) => diff.has(k))
  const lines = []
  const add = (name, value) => lines.push(`--mb-${name}: ${value};`)
  if (any('canvasL', 'canvasD')) add('canvas', pair(d, 'canvas'))
  if (any('surfaceL', 'surfaceD')) add('surface', pair(d, 'surface'))
  if (any('textL', 'textD')) add('ink', pair(d, 'text'))
  if (any('textL', 'textD', 'canvasL', 'canvasD', 'surfaceL', 'surfaceD')) {
    add('muted', `light-dark(${mix(d.textL, d.canvasL, 0.36)}, ${mix(d.textD, d.canvasD, 0.36)})`)
    add('cta-bg', `light-dark(${d.textL}, ${d.textD})`)
    add('cta-fg', `light-dark(${d.surfaceL}, ${d.canvasD})`)
  }
  if (any('accentL', 'accentD', 'canvasL', 'canvasD', 'surfaceL', 'surfaceD', 'textL', 'textD')) {
    const [tl, td] = accentText(d)
    if (any('accentL', 'accentD')) {
      add('accent', pair(d, 'accent'))
      add('accent-secondary', `light-dark(${d.accentL}, ${d.accentD})`)
    }
    add('accent-text', `light-dark(${tl}, ${td})`)
  }
  if (any('lineL', 'lineD', 'lineAlphaL', 'lineAlphaD')) add('line', `light-dark(${hexA(d.lineL, d.lineAlphaL)}, ${hexA(d.lineD, d.lineAlphaD)})`)
  for (const role of Object.keys(ROLES)) {
    const family = role === 'display' ? 'display' : role === 'body' ? 'sans' : 'mono'
    if (diff.has(`${role}Face`)) add(family, FACES[d[`${role}Face`]].css)
    if (diff.has(`${role}Size`)) add(`${role}-scale`, d[`${role}Size`] / 100)
    if (diff.has(`${role}Weight`)) add(`${role === 'meta' ? 'mono' : role}-weight`, d[`${role}Weight`])
    if (diff.has(`${role}Leading`)) add(`${role === 'meta' ? 'mono' : role}-leading`, d[`${role}Leading`] / 100)
    if (diff.has(`${role}Tracking`)) add(`${role}-tracking`, `${d[`${role}Tracking`] / 1000}em`)
  }
  if (diff.has('measure')) add('measure', `${d.measure}ch`)
  if (diff.has('margin')) {
    const m = d.margin / 100
    add('gutter', `clamp(${Math.round(20 * m)}px, ${+(3.4 * m).toFixed(2)}vw, ${Math.round(48 * m)}px)`)
  }
  if (diff.has('gap')) for (const n of SPACE) add(`space-${n}`, `${Math.round(n * 4 * d.gap / 100)}px`)
  if (diff.has('pad')) add('pad', `${d.pad}px`)
  if (diff.has('row')) add('row', `${d.row}px`)
  if (diff.has('radius')) add('card-radius', `${d.radius}px`)
  if (diff.has('stroke')) add('stroke', `${d.stroke}px`)
  if (any('stroke', 'lineL', 'lineD', 'lineAlphaL', 'lineAlphaD')) add('hairline', 'var(--mb-stroke) solid var(--mb-line)')
  if (diff.has('elevation')) add('shadow', SHADOWS[d.elevation])
  if (diff.has('button')) add('pill-radius', d.button >= 25 ? '9999px' : `${d.button}px`)
  if (diff.has('size')) add('tap', `${d.size}px`)
  if (diff.has('press')) add('press-scale', +(1 - d.press / 100).toFixed(3))
  if (diff.has('timing')) {
    add('tint-time', ms(d.timing * 0.75))
    add('press-time', ms(d.timing))
    add('lift-time', ms(d.timing * 1.375))
    add('drawer-time', ms(d.timing * 1.75))
  }
  if (diff.has('intensity')) add('field-intensity', d.intensity / 100)
  if (diff.has('cell')) add('field-cell', `${d.cell * 4}px`)
  if (diff.has('dot')) add('field-dot', d.dot / 100)
  if (diff.has('calm')) add('calm-feather', `${d.calm}px`)
  return lines
}

export function css(design, selector = ':root') {
  const lines = cssLines(design)
  const body = lines.length ? lines.map((l) => `  ${l}`).join('\n') : '  /* Manaburn defaults: nothing to override. */'
  return `${selector} {\n${body}\n}\n`
}

export const lensCss = (design, selector = '.mb-field') => {
  const d = normalize(design)
  return `${selector} { --mb-lens-size: ${Math.round(320 * d.lensReach / 100)}px; --mb-lens-opacity: ${Math.min(1, d.lens / 100)}; --mb-ripple-size: ${Math.round(360 * d.rippleReach / 100)}px; --mb-ripple-opacity: ${Math.min(1, d.ripple / 100)}; }\n`
}

export const springFor = (design) => {
  const d = normalize(design)
  return { leadingK: d.stiffness, trailingK: Math.round(d.stiffness / 2), dampingRatio: d.damping / 100 }
}

export function fieldFor(design, fallbackForm = 'organic') {
  const d = normalize(design)
  const accent = !(d.accentL === DEFAULTS.accentL && d.accentD === DEFAULTS.accentD)
  const resolvedForm = d.form === 'auto' ? (FIELD_FORMS.includes(fallbackForm) ? fallbackForm : 'organic') : d.form
  return {
    form: resolvedForm,
    texture: d.texture,
    cell: d.cell,
    dot: d.dot / 100,
    count: d.count,
    speed: d.speed / 100,
    balance: d.balance / 100,
    calm: d.calm,
    lens: d.lens / 100,
    lensReach: d.lensReach / 100,
    ripple: d.ripple / 100,
    rippleReach: d.rippleReach / 100,
    colors: {
      canvas: [d.canvasL, d.canvasD],
      ink: [d.textL, d.textD === DEFAULTS.textD && d.canvasD === DEFAULTS.canvasD ? '#8F99A6' : mix(d.textD, d.canvasD, 0.35)],
      accent: accent ? [d.accentL, d.accentD] : null,
    },
  }
}

export function exportJSON(design, fallbackForm = 'organic') {
  const d = normalize(design)
  const field = fieldFor(d, fallbackForm)
  delete field.form
  return JSON.stringify({
    manaburn: Object.fromEntries(changed(d).map((k) => [k, d[k]])),
    css: cssLines(d),
    springs: { segment: springFor(d) },
    field: { ...field, form: d.form },
  }, null, 2)
}

/** Short package-only ESM recipe that reproduces `design` outside the playground. */
export function exportConsumerCode(design) {
  const d = normalize(design)
  const delta = Object.fromEntries(changed(d).map((k) => [k, d[k]]))
  const body = JSON.stringify(delta, null, 2)
  const pkg = '@misty-step/manaburn'
  const imp = (names, file) => `import { ${names} } ${'fr' + 'om'} '${pkg}/${file}'`
  return [
    imp('createTheme', 'theme.mjs'),
    imp('mountSurface', 'design.mjs'),
    imp('mountSegment', 'motion.mjs'),
    '',
    `const design = ${body}`,
    'const theme = createTheme()',
    'const surface = mountSurface({',
    '  design,',
    '  theme: theme.resolved,',
    "  fieldBox: document.querySelector('.mb-field'),",
    "  canvas: document.querySelector('.mb-field canvas'),",
    "  calmBox: () => document.querySelector('[data-calm]'),",
    '})',
    'theme.subscribe(({ resolved }) => surface.setTheme(resolved))',
    "document.querySelectorAll('.mb-segment').forEach((seg) =>",
    '  mountSegment(seg, { manageSelection: true, spring: surface.springConfig() }),',
    ')',
    '',
  ].join('\n')
}

// ---- Strict-CSP consumer runtime -------------------------------------------
const DEFAULT_OPEN_IGNORE = 'a, button, input, label, select, summary, textarea, table, [data-mb-no-poke]'

/**
 * Mount a complete Manaburn surface using only the package:
 * - applies design custom properties via an adopted CSSStyleSheet (no inline attributes)
 * - mounts the WebGL2 living halftone field
 * - drives CSS-texture pointer lens & poke ripples for `dots` and `hatch`
 * - wires pointer, poke, leave, resize, and reduced-motion listeners cleanly
 */
export function mountSurface({
  design = DEFAULTS,
  selector = ':root',
  fieldBox = null,
  canvas = null,
  calmBox = () => null,
  theme = 'light',
  fallbackForm = 'organic',
  ignorePointer = () => false,
  openGround,
  doc = document,
  win = window,
} = {}) {
  let current = normalize(design)
  let currentFallback = fallbackForm
  const sheet = new CSSStyleSheet()
  doc.adoptedStyleSheets = [...doc.adoptedStyleSheets, sheet]

  const motion = win.matchMedia('(prefers-reduced-motion: reduce)')
  const field = fieldBox && canvas ? mountField(fieldBox, canvas, theme, calmBox) : null

  let lensEl = fieldBox?.querySelector('.mb-field-lens, .kit-lens') ?? null
  let createdLens = false
  if (fieldBox && !lensEl) {
    lensEl = doc.createElement('span')
    lensEl.className = 'mb-field-lens'
    fieldBox.append(lensEl)
    createdLens = true
  }

  const lx = spring(90, 17)
  const ly = spring(90, 17)
  const lensPin = lensEl ? pinFrame(lensEl) : null
  let lensShown = false

  function lensOff() {
    cancelSpringTask(paintLens)
    lensShown = false
    lensEl?.classList.remove('on')
  }

  const paintLens = (dt) => {
    const a = stepSpring(lx, dt)
    const b = stepSpring(ly, dt)
    lensPin?.set({ transform: `translate(${lx.x}px, ${ly.x}px)` })
    return a && b
  }

  function cssPointer(x, y) {
    if (!lensEl) return
    const { leadingK, dampingRatio } = springFor(current)
    tuneSpring(lx, leadingK / 4, dampingRatio)
    tuneSpring(ly, leadingK / 4, dampingRatio)
    if (!lensShown) {
      snapSpring(lx, x)
      snapSpring(ly, y)
    }
    lx.t = x
    ly.t = y
    lensPin?.set({ transform: `translate(${lx.x}px, ${ly.x}px)` })
    lensShown = true
    lensEl.classList.add('on')
    runSprings(paintLens)
  }

  const ripples = new Set()
  function stopRipples() {
    for (const animation of ripples) animation.cancel()
  }
  function cssRipple(x, y) {
    if (!fieldBox) return
    const ring = doc.createElement('span')
    ring.className = 'mb-field-ripple'
    fieldBox.append(ring)
    const animation = ring.animate(
      [{ transform: `translate(${x}px, ${y}px) scale(.1)`, opacity: 0.7 }, { transform: `translate(${x}px, ${y}px) scale(1)`, opacity: 0 }],
      { duration: 700, easing: EASE_OUT },
    )
    ripples.add(animation)
    animation.onfinish = animation.oncancel = () => {
      ripples.delete(animation)
      ring.remove()
    }
  }

  const isOpenGround = openGround ?? ((target) => !target?.closest?.(DEFAULT_OPEN_IGNORE))
  const live2D = (d) => d.texture === 'dots' || d.texture === 'hatch'

  function apply(nextDesign, { fallbackForm: nextFallback, origin = null } = {}) {
    current = normalize(nextDesign)
    if (nextFallback) currentFallback = nextFallback
    sheet.replaceSync(css(current, selector) + lensCss(current, '.mb-field'))
    if (!live2D(current) || !current.lens) lensOff()
    if (!live2D(current) || !current.ripple) stopRipples()
    if (fieldBox) fieldBox.dataset.mbTexture = current.texture
    if (field) {
      const f = fieldFor(current, currentFallback)
      field.setColors(f.colors)
      field.tune(f)
      field.setForm(f.form, origin)
      field.pause(current.texture !== 'halftone')
      if (current.texture === 'off' || current.texture === 'still' || (current.lens === 0 && current.ripple === 0)) {
        field.leave()
      }
    }
    return current
  }

  const onMove = (e) => {
    if (e.pointerType !== 'mouse' && !e.buttons) return
    if (ignorePointer(e.target)) return
    if (current.lens === 0 || current.texture === 'off' || current.texture === 'still') return
    if (current.texture === 'halftone') field?.pointer(e.clientX, e.clientY)
    else if (live2D(current) && !motion.matches) cssPointer(e.clientX, e.clientY)
  }
  const onDown = (e) => {
    if (ignorePointer(e.target)) return
    if (current.texture === 'off' || current.texture === 'still') return
    const doRipple = current.ripple > 0 && isOpenGround(e.target)
    if (current.texture === 'halftone') {
      if (current.lens > 0) field?.pointer(e.clientX, e.clientY)
      if (doRipple) field?.poke(e.clientX, e.clientY)
    } else if (!motion.matches) {
      if (current.lens > 0) cssPointer(e.clientX, e.clientY)
      if (doRipple) cssRipple(e.clientX, e.clientY)
    }
  }
  const leave = () => {
    field?.leave()
    lensOff()
  }
  const onUp = (e) => { if (e.pointerType !== 'mouse') leave() }
  const onMotion = () => {
    lensOff()
    stopRipples()
  }

  if (fieldBox) {
    win.addEventListener('pointermove', onMove, { passive: true })
    win.addEventListener('pointerdown', onDown, { passive: true })
    win.addEventListener('pointerup', onUp, { passive: true })
    win.addEventListener('pointercancel', leave)
    win.addEventListener('blur', leave)
    doc.documentElement.addEventListener('pointerleave', leave)
    motion.addEventListener('change', onMotion)
  }

  apply(current)

  return {
    field,
    apply,
    setTheme(resolved, origin = null) {
      field?.setTheme(resolved, origin)
    },
    setForm(form, origin = null) {
      field?.setForm(form, origin)
    },
    measureCalm(snap = false) {
      field?.measureCalm(snap)
    },
    leave,
    springConfig: () => springFor(current),
    current: () => ({ ...current }),
    destroy() {
      lensOff()
      stopRipples()
      lensPin?.clear()
      if (createdLens) lensEl?.remove()
      field?.destroy()
      if (fieldBox) {
        win.removeEventListener('pointermove', onMove)
        win.removeEventListener('pointerdown', onDown)
        win.removeEventListener('pointerup', onUp)
        win.removeEventListener('pointercancel', leave)
        win.removeEventListener('blur', leave)
        doc.documentElement.removeEventListener('pointerleave', leave)
        motion.removeEventListener('change', onMotion)
      }
      doc.adoptedStyleSheets = doc.adoptedStyleSheets.filter((s) => s !== sheet)
    },
  }
}
