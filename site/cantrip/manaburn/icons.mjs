/**
 * Drawn 16x16 SVG icons for Manaburn interfaces: consistent 1.4-1.6px stroke,
 * crisp familiar metaphors for navigation, actions and status. Pure DOM
 * construction (no markup strings, strict-CSP safe).
 */
const SVG_NS_ATTR = 'xmlns="http://www.w3.org/2000/svg"'
const SVG_NS = SVG_NS_ATTR.slice(7, -1)

const p = (d, extra = {}) => ['path', { d, fill: 'none', stroke: 'currentColor', 'stroke-width': '1.5', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', ...extra }]
const c = (cx, cy, r, extra = {}) => ['circle', { cx: String(cx), cy: String(cy), r: String(r), fill: 'none', stroke: 'currentColor', 'stroke-width': '1.4', ...extra }]

const dot = (cx, cy) => ['circle', { cx, cy, r: 1, fill: 'currentColor' }]
const icon = (...parts) => Object.freeze(parts)

export const ICONS = Object.freeze({
  system: Object.freeze([
    ['path', { d: 'M8 2a6 6 0 1 1 0 12A6 6 0 0 1 8 2Z', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.4' }],
    ['path', { d: 'M8 2a6 6 0 0 1 0 12Z', fill: 'currentColor' }],
  ]),
  light: Object.freeze([
    c(8, 8, 3, { 'stroke-width': '1.3' }),
    p('M8 1v2m0 10v2M1 8h2m10 0h2M3 3l1.4 1.4m7.2 7.2L13 13M3 13l1.4-1.4m7.2-7.2L13 3', { 'stroke-width': '1.2' }),
  ]),
  dark: Object.freeze([
    ['path', { d: 'M13.8 9.2A5.2 5.2 0 0 1 6.8 2.2a5.9 5.9 0 1 0 7 7Z', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.3', 'stroke-linejoin': 'round' }],
  ]),
  search: Object.freeze([c(7, 7, 4.6, { 'stroke-width': '1.5' }), p('m10.4 10.4 3.4 3.4')]),
  chevron: Object.freeze([p('m5 6 3 3 3-3')]),
  back: Object.freeze([p('m10 3.5-4.5 4.5 4.5 4.5')]),
  arrow: Object.freeze([p('M2.5 8h10.5M9 4l4 4-4 4', { 'stroke-width': '1.6' })]),
  out: Object.freeze([p('M4.5 11.5 11.5 4.5M6 4.5h5.5V10')]),
  plus: Object.freeze([p('M8 3v10M3 8h10')]),
  reset: Object.freeze([
    p('M3.2 6.2A5 5 0 1 1 3 9.6', { 'stroke-width': '1.4' }),
    p('M2.6 2.8v3.6h3.6', { 'stroke-width': '1.4' }),
  ]),
  sliders: Object.freeze([
    p('M2 4.5h7m3 0h2M2 11.5h2m3 0h7', { 'stroke-width': '1.4' }),
    c(10.5, 4.5, 1.6),
    c(5.5, 11.5, 1.6),
  ]),
  hide: Object.freeze([p('M5.5 3.5 10 8l-4.5 4.5')]),
  pick: Object.freeze([c(8, 8, 4.2), p('M8 1v3m0 8v3M1 8h3m8 0h3', { 'stroke-width': '1.4' })]),
  check: Object.freeze([p('m3.5 8.4 2.9 2.9 6.1-6.6', { 'stroke-width': '1.6' })]),
  x: Object.freeze([p('m4.5 4.5 7 7m0-7-7 7')]),
  info: Object.freeze([c(8, 8, 6, { 'stroke-width': '1.3' }), p('M8 7.2v4M8 4.8v.2')]),
  alert: Object.freeze([
    p('M8 2.4 14 13H2L8 2.4Z', { 'stroke-width': '1.35' }),
    p('M8 6.3v3.1M8 11.2v.2', { 'stroke-width': '1.45' }),
  ]),
  sort: Object.freeze([p('m5 6.5 3-3 3 3M5 9.5l3 3 3-3', { 'stroke-width': '1.4' })]),
  copy: Object.freeze([
    ['rect', { x: '5.5', y: '5.5', width: '7.5', height: '7.5', rx: '1.5', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.4' }],
    p('M3.5 10.5H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h6.5a1 1 0 0 1 1 1v.5', { 'stroke-width': '1.4' }),
  ]),
  refresh: Object.freeze([
    p('M13 8a5 5 0 1 1-1.4-3.5M13 3v3h-3', { 'stroke-width': '1.4' }),
  ]),
  pause: Object.freeze([p('M5.5 3.5v9M10.5 3.5v9', { 'stroke-width': '1.7' })]),
  play: Object.freeze([['polygon', { points: '5,3.3 13,8 5,12.7', fill: 'currentColor' }]]),
  layers: Object.freeze([
    p('M8 2.5 14 5.8 8 9 2 5.8 8 2.5Z', { 'stroke-width': '1.35' }),
    p('m2 9.2 6 3.2 6-3.2', { 'stroke-width': '1.35' }),
  ]),
  // Navigation and layout
  home: icon(p('M1.5 7.25 8 1.75l6.5 5.5M3 6.25V14h3.5V9.5h3V14H13V6.25')),
  menu: icon(p('M2 3.5h12M2 8h12M2 12.5h12')),
  grid: icon(p('M2 2h4.25v4.25H2zM9.75 2H14v4.25H9.75zM2 9.75h4.25V14H2zM9.75 9.75H14V14H9.75z')),
  sidebar: icon(p('M3 2.5h10a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12V4A1.5 1.5 0 0 1 3 2.5ZM6 2.5v11')),
  more: icon(dot(3,8), dot(8,8), dot(13,8)),
  expand: icon(p('M6 2H2v4m8-4h4v4M2 10v4h4m8-4v4h-4')),
  collapse: icon(p('M2 6h4V2m4 0v4h4M6 14v-4H2m12 0h-4v4')),
  list: icon(dot(2,3.5), dot(2,8), dot(2,12.5), p('M5.5 3.5H14M5.5 8H14m-8.5 4.5H14')),
  filter: icon(p('M1.5 2.5h13L10 8v4l-4 2V8Z')),
  minus: icon(p('M3 8h10')),

  // Common actions
  link: icon(p('M6 10l4-4M4.5 7 3 8.5A3.18 3.18 0 0 0 7.5 13L9 11.5M7 4.5 8.5 3A3.18 3.18 0 0 1 13 7.5L11.5 9')),
  bookmark: icon(p('M3.5 14V3a1 1 0 0 1 1-1h7a1 1 0 0 1 1 1v11L8 11Z')),
  heart: icon(p('M8 14S1.5 9.45 1.5 5.5C1.5 1.8 6 1 8 4.1c2-3.1 6.5-2.3 6.5 1.4C14.5 9.45 8 14 8 14Z')),
  star: icon(p('M8 1.5 10 5.6l4.5.7-3.25 3.15.75 4.55-4-2.1L4 14l.75-4.55L1.5 6.3 6 5.6Z')),
  pin: icon(p('m8 1.5 6.5 6.5-1.75.25L10 11l-.25 2L3 6.25 5 6l2.75-2.75ZM6.5 9.5l-5 5')),
  share: icon(c(3.5,8,2), c(12,3,2), c(12,13,2), p('m5.25 7 5-3m-5 5 5 3')),
  download: icon(p('M8 1.5v8M4.5 6.5 8 10l3.5-3.5M2 10v3a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1v-3')),
  upload: icon(p('M8 10V2M4.5 5.5 8 2l3.5 3.5M2 10v3a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1v-3')),
  trash: icon(p('M2 4h12M6 4V2h4v2M3.5 4l.75 10h7.5l.75-10M7 7v4m2-4v4', { 'stroke-width': '1.3' })),
  edit: icon(p('m2 14 .75-3.5L11.5 1.75l2.75 2.75-8.75 8.75ZM9.5 3.75l2.75 2.75')),
  lock: icon(p('M3 7h10v7H3zM5 7V4.5a3 3 0 0 1 6 0V7M8 10v1')),
  unlock: icon(p('M3 7h10v7H3zM5 7V4.5a3 3 0 0 1 6 0M8 10v1')),
  eye: icon(p('M1.25 8Q8-2.25 14.75 8 8 18.25 1.25 8Z'), c(8,8,2.25)),

  // Library and tools
  file: icon(p('M3 1.5h6L13 5.5v9H3ZM9 1.5v4h4M6 9h4m-4 2.5h3', { 'stroke-width': '1.35' })),
  folder: icon(p('M1.5 3H6l2 2h6.5v8.5h-13ZM1.5 7.5h13')),
  book: icon(p('M8 4Q5.5 2 1.5 2.5v10Q5.5 12 8 14q2.5-2 6.5-1.5v-10Q10.5 2 8 4Zm0 0v10')),
  archive: icon(p('M1.5 2.5h13V6h-13zM3 6v7.5h10V6M6.5 9h3')),
  inbox: icon(p('M1.5 9 4 2.5h8L14.5 9v4.5h-13ZM1.5 9h4l1.25 1.75h2.5L10.5 9h4')),
  calendar: icon(p('M2 3.5h12V14H2zM5 1.5v4m6-4v4M2 7.5h12'), dot(5.5,10.5)),
  clock: icon(c(8,8,6.25), p('M8 4.5V8l2.75 1.75')),
  user: icon(c(8,5,3), p('M2.5 14c.5-5.5 10.5-5.5 11 0')),
  mail: icon(p('M1.5 3h13v10h-13ZM2 4l6 5 6-5')),
  bell: icon(p('M3.5 7a4.5 4.5 0 1 1 9 0c0 2.5.5 3 1.5 4.5H2C3 10 3.5 9.5 3.5 7ZM6.5 13.5q1.5 2 3 0M8 1.5v1')),
  image: icon(p('M1.5 2.5h13v11h-13ZM2 12l4-4 3 3 2-2 3.5 3.5'), c(10.75,5.75,1.25)),
  camera: icon(p('M1.5 5H5l1-2h4l1 2h3.5v8h-13Z'), c(8,8.75,2.25)),
  compass: icon(c(8,8,6.5), p('m5 11 1.75-4.25L11 5 9.25 9.25Z', { 'stroke-width': '1.2' })),
  brush: icon(p('M6 9 12.25 2.25Q14 1 14 3L8 10.5M6 9c-3 0-2.5 3.5-4.5 4.5 4 1.25 7 0 6.5-3Z')),
  'st-review': Object.freeze([['circle', { cx: '8', cy: '8', r: '4', fill: 'currentColor' }]]),
  'st-running': Object.freeze([
    c(8, 8, 5),
    ['path', { d: 'M8 3a5 5 0 0 1 0 10Z', fill: 'currentColor' }],
  ]),
  'st-failed': Object.freeze([
    c(8, 8, 5.6),
    p('m5.9 5.9 4.2 4.2m0-4.2-4.2 4.2', { 'stroke-width': '1.4' }),
  ]),
  'st-passed': Object.freeze([p('m3.5 8.4 2.9 2.9 6.1-6.6', { 'stroke-width': '1.6' })]),
})

export const ICON_NAMES = Object.freeze(Object.keys(ICONS))

/** Create an inline SVG element for a drawn Manaburn icon. */
export function createIcon(name, { size = 16, className = '', label = '', doc = document } = {}) {
  const shapes = ICONS[name] ?? ICONS.info
  const svg = doc.createElementNS(SVG_NS, 'svg')
  svg.setAttribute('viewBox', '0 0 16 16')
  svg.setAttribute('width', String(size))
  svg.setAttribute('height', String(size))
  svg.setAttribute('focusable', 'false')
  if (className) svg.setAttribute('class', className)
  if (label) {
    svg.setAttribute('role', 'img')
    svg.setAttribute('aria-label', label)
  } else {
    svg.setAttribute('aria-hidden', 'true')
  }
  for (const [tag, attrs] of shapes) {
    const node = doc.createElementNS(SVG_NS, tag)
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v)
    svg.append(node)
  }
  return svg
}
