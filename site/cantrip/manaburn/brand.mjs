/**
 * Companion mark studies, halftone glyphs and the Misty Step waiting cadence.
 * The official studio artwork lives in mark.svg and mark-dark.svg.
 */
const SVG_NS_ATTR = 'xmlns="http://www.w3.org/2000/svg"'
const SVG_NS = SVG_NS_ATTR.slice(7, -1)

const svgEl = (doc, tag, attrs = {}) => {
  const node = doc.createElementNS(SVG_NS, tag)
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v))
  return node
}

// Keep demonstration identities addressable by the original kit and shared links.
export const PRODUCT_MARKS = Object.freeze({
  spellbook: Object.freeze({
    label: 'Spellbook',
    summary: 'Concept · A spark rises from the fold of an open book.',
    shapes: [
      ['path', { d: 'M2 9C7 9 12 12 15 17V28C11 25 7 23.5 2 23Z', fill: 'var(--mb-ink)' }],
      ['path', { d: 'M30 9C25 9 20 12 17 17V28C21 25 25 23.5 30 23Z', fill: 'var(--mb-ink)' }],
      ['path', { d: 'M16 1Q16.8 6.2 22 7Q16.8 7.8 16 13Q15.2 7.8 10 7Q15.2 6.2 16 1Z', fill: 'var(--mb-accent)' }],
    ],
  }),
  overmind: Object.freeze({
    label: 'Overmind',
    summary: 'Concept · Two paths orbit a single watchful eye.',
    shapes: [
      ['path', { d: 'M1 18C5 5 20 1 30 13C21 8 12 8 1 18Z', fill: 'var(--mb-ink)' }],
      ['path', { d: 'M31 14C27 27 12 31 2 19C11 24 20 24 31 14Z', fill: 'var(--mb-ink)' }],
      ['circle', { cx: '16', cy: '16', r: '4.5', fill: 'var(--mb-accent)' }],
    ],
  }),
  folio: Object.freeze({
    label: 'Folio',
    summary: 'Demo · A reading journal with a botanical mark.',
    shapes: [
      ['rect', { x: '4.5', y: '6', width: '5', height: '20', rx: '2.5', fill: 'var(--mb-ink)' }],
      ['rect', { x: '12.5', y: '6', width: '5', height: '14', rx: '2.5', fill: 'var(--mb-muted)' }],
      ['circle', { cx: '15', cy: '23.5', r: '2.5', fill: 'var(--mb-accent)' }],
      ['rect', { x: '20.5', y: '10', width: '5', height: '16', rx: '2.5', fill: 'var(--mb-accent)' }],
    ],
  }),
  instrument: Object.freeze({
    label: 'Instrument',
    summary: 'Demo · A monitor with a signal above the last bar.',
    shapes: [
      ['rect', { x: '4', y: '14', width: '6', height: '12', fill: 'var(--mb-ink)' }],
      ['rect', { x: '13', y: '6', width: '6', height: '20', fill: 'var(--mb-muted)' }],
      ['rect', { x: '22', y: '10', width: '6', height: '16', fill: 'var(--mb-ink)' }],
      ['rect', { x: '22', y: '4', width: '6', height: '4', fill: 'var(--mb-accent)' }],
    ],
  }),
})

export function createProductMark(variant, { size = 32, className = 'mb-brand-mark', label = '', doc = document } = {}) {
  const spec = PRODUCT_MARKS[variant] ?? PRODUCT_MARKS.spellbook
  const svg = svgEl(doc, 'svg', { viewBox: '0 0 32 32', width: size, height: size, fill: 'none', focusable: 'false' })
  if (className) svg.setAttribute('class', className)
  if (label) {
    svg.setAttribute('role', 'img')
    svg.setAttribute('aria-label', label)
  } else {
    svg.setAttribute('aria-hidden', 'true')
  }
  for (const [tag, attrs] of spec.shapes) svg.append(svgEl(doc, tag, attrs))
  return svg
}

/**
 * 5x5 halftone matrix patterns translating each living field behavior into a
 * crisp icon-scale emblem: 0 = empty, 1 = ink dot, 2 = accent dot, 3 = muted dot.
 */
const FIELD_MATRICES = Object.freeze({
  organic: [
    [0, 0, 0, 3, 0],
    [0, 3, 0, 0, 0],
    [3, 1, 2, 3, 0],
    [1, 2, 2, 1, 0],
    [0, 1, 1, 3, 0],
  ],
  currents: [
    [0, 0, 0, 3, 1],
    [3, 0, 1, 2, 0],
    [1, 2, 0, 0, 1],
    [0, 0, 1, 2, 0],
    [1, 2, 0, 0, 0],
  ],
  caustics: [
    [3, 0, 2, 0, 3],
    [0, 1, 0, 1, 0],
    [2, 0, 0, 0, 2],
    [0, 1, 0, 1, 0],
    [3, 0, 2, 0, 3],
  ],
  flock: [
    [0, 0, 0, 0, 0],
    [0, 0, 1, 0, 1],
    [1, 0, 0, 2, 0],
    [0, 2, 1, 0, 0],
    [0, 0, 0, 0, 0],
  ],
  bloom: [
    [0, 0, 1, 0, 0],
    [0, 2, 0, 2, 0],
    [1, 0, 3, 0, 1],
    [0, 2, 0, 2, 0],
    [0, 0, 1, 0, 0],
  ],
  cinders: [
    [0, 0, 2, 0, 0],
    [0, 0, 1, 0, 2],
    [0, 3, 0, 0, 1],
    [0, 2, 0, 3, 0],
    [1, 0, 0, 0, 0],
  ],
})

const MATRIX_TONES = { 1: 'var(--mb-ink)', 2: 'var(--mb-accent)', 3: 'var(--mb-muted)' }

/**
 * Build a 32x32 halftone field-echo glyph that visually embodies a living
 * field behavior at icon scale, reflecting dot scale and crisp vs round form.
 */
export function createFieldGlyph(form = 'organic', { size = 32, dot = 1, sharp = false, className = 'mb-field-glyph', label = '', doc = document } = {}) {
  const grid = FIELD_MATRICES[form] ?? FIELD_MATRICES.organic
  const svg = svgEl(doc, 'svg', { viewBox: '0 0 32 32', width: size, height: size, fill: 'none', focusable: 'false' })
  if (className) svg.setAttribute('class', className)
  if (label) {
    svg.setAttribute('role', 'img')
    svg.setAttribute('aria-label', label)
  } else {
    svg.setAttribute('aria-hidden', 'true')
  }
  const scale = Math.min(1, Math.max(0.45, Number(dot) || 1))
  const rBase = 2.1 * scale
  for (let row = 0; row < 5; row++) {
    for (let col = 0; col < 5; col++) {
      const code = grid[row][col]
      if (!code) continue
      const cx = 4 + col * 6
      const cy = 4 + row * 6
      const r = code === 2 ? rBase * 1.08 : code === 3 ? rBase * 0.78 : rBase
      if (sharp) {
        const d = r * 1.9
        svg.append(svgEl(doc, 'rect', { x: (cx - d / 2).toFixed(2), y: (cy - d / 2).toFixed(2), width: d.toFixed(2), height: d.toFixed(2), fill: MATRIX_TONES[code] }))
      } else {
        svg.append(svgEl(doc, 'circle', { cx: cx.toFixed(1), cy: cy.toFixed(1), r: r.toFixed(2), fill: MATRIX_TONES[code] }))
      }
    }
  }
  return svg
}

/**
 * Create the 3-bar halftone cadence waiting mark (.mb-pulse): three tilted
 * strokes echoing the canonical mark instead of a generic spinning ring.
 */
export function createCadenceMark({ className = 'mb-pulse', label = '', doc = document } = {}) {
  const span = doc.createElement('span')
  span.className = className
  if (label) {
    span.setAttribute('role', 'status')
    span.setAttribute('aria-label', label)
  } else {
    span.setAttribute('aria-hidden', 'true')
  }
  for (let i = 0; i < 3; i++) {
    const bar = doc.createElement('i')
    span.append(bar)
  }
  return span
}
