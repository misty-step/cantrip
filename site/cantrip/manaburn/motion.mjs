import { cancelSpringTask, runSprings, snapSpring, spring, stepSpring, tuneSpring } from './springs.mjs'

/**
 * Interruptible motion primitives for Manaburn:
 * - pinFrame(): strict-CSP WAAPI frame painter (zero inline style attributes)
 * - createSegmentState() / mountSegment(): N-item spring selection follower
 * - mountTabs(): spring sliding indicator for underlined tab rows
 * - createSwapper(): interruptible WAAPI panel & state transition controller
 * - createFlowMachine(): deterministic interruptible waiting / error / empty / return state machine
 */

export const DEFAULT_SPRING = Object.freeze({ leadingK: 520, trailingK: 260, dampingRatio: 0.78 })
export const EASE_OUT = 'cubic-bezier(0.23, 1, 0.32, 1)'
export const EASE_IN_OUT = 'cubic-bezier(0.77, 0, 0.175, 1)'

const reducedMotion = () => (
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-reduced-motion: reduce)')
    : { matches: false, addEventListener() {}, removeEventListener() {} }
)

/** Hold a computed visual frame on `node` using WAAPI without style attributes. */
export function pinFrame(node) {
  let anim
  return {
    set(frame) {
      if (!node || typeof node.animate !== 'function') return
      if (anim) anim.effect.setKeyframes([frame, frame])
      else {
        anim = node.animate([frame, frame], { duration: 1000, fill: 'both' })
        anim.pause()
        anim.currentTime = 0
      }
    },
    clear() {
      anim?.cancel()
      anim = undefined
    },
  }
}

/**
 * Pure deterministic spring state machine for an N-item segmented selector.
 * Tracks leading and trailing edge insets in pixels so selection glides cleanly
 * across Day / Week / Month (or any N items) and retargets mid-flight from live
 * position and velocity when interrupted.
 */
export function createSegmentState(items = [], springCfg = DEFAULT_SPRING, initialIndex = 0) {
  let cfg = {
    leadingK: Math.max(20, Number(springCfg?.leadingK) || DEFAULT_SPRING.leadingK),
    trailingK: Math.max(10, Number(springCfg?.trailingK) || DEFAULT_SPRING.trailingK),
    dampingRatio: Math.max(0.1, Number(springCfg?.dampingRatio) || DEFAULT_SPRING.dampingRatio),
  }
  let trackWidth = 0
  let insets = []
  let index = 0
  let settled = true
  const left = spring(cfg.leadingK, 2 * Math.sqrt(cfg.leadingK) * cfg.dampingRatio, 0)
  const right = spring(cfg.trailingK, 2 * Math.sqrt(cfg.trailingK) * cfg.dampingRatio, 0)

  function normalizeItems(nextItems) {
    const clean = (Array.isArray(nextItems) ? nextItems : []).map((b) => ({
      left: Math.max(0, Number(b?.left) || 0),
      width: Math.max(0, Number(b?.width) || 0),
    }))
    trackWidth = clean.reduce((max, b) => Math.max(max, b.left + b.width), 0)
    insets = clean.map((b) => ({
      left: b.left,
      right: Math.max(0, trackWidth - b.left - b.width),
    }))
  }

  function clampIndex(i) {
    if (!insets.length) return 0
    return Math.min(insets.length - 1, Math.max(0, Math.trunc(Number(i) || 0)))
  }

  function snapTo(i) {
    index = clampIndex(i)
    const target = insets[index] ?? { left: 0, right: 0 }
    snapSpring(left, target.left)
    snapSpring(right, target.right)
    settled = true
  }

  normalizeItems(items)
  snapTo(initialIndex)

  function select(nextIndex, { snap = false, reduced = false } = {}) {
    const clamped = clampIndex(nextIndex)
    const target = insets[clamped] ?? { left: 0, right: 0 }
    index = clamped
    if (snap || reduced || !insets.length) {
      snapTo(clamped)
      return inspect()
    }
    const movingRight = target.left > left.x || (target.left === left.x && target.right < right.x)
    tuneSpring(left, movingRight ? cfg.trailingK : cfg.leadingK, cfg.dampingRatio)
    tuneSpring(right, movingRight ? cfg.leadingK : cfg.trailingK, cfg.dampingRatio)
    left.t = target.left
    right.t = target.right
    settled = Math.abs(left.x - left.t) < 0.02 && Math.abs(right.x - right.t) < 0.02 && Math.abs(left.v) < 0.02 && Math.abs(right.v) < 0.02
    return inspect()
  }

  function resize(nextItems) {
    normalizeItems(nextItems)
    snapTo(index)
    return inspect()
  }

  function setSpring(nextCfg = {}) {
    cfg = {
      leadingK: Math.max(20, Number(nextCfg.leadingK) || cfg.leadingK),
      trailingK: Math.max(10, Number(nextCfg.trailingK) || cfg.trailingK),
      dampingRatio: Math.max(0.1, Number(nextCfg.dampingRatio) || cfg.dampingRatio),
    }
    if (!settled) {
      const target = insets[index] ?? { left: 0, right: 0 }
      const movingRight = target.left > left.x
      tuneSpring(left, movingRight ? cfg.trailingK : cfg.leadingK, cfg.dampingRatio)
      tuneSpring(right, movingRight ? cfg.leadingK : cfg.trailingK, cfg.dampingRatio)
    }
    return { ...cfg }
  }

  function step(dt) {
    const safeDt = Math.min(0.05, Math.max(0, Number(dt) || 0))
    if (settled || safeDt <= 0) return inspect()
    const a = stepSpring(left, safeDt)
    const b = stepSpring(right, safeDt)
    if (a && b) {
      const target = insets[index] ?? { left: 0, right: 0 }
      snapSpring(left, target.left)
      snapSpring(right, target.right)
      settled = true
    }
    return inspect()
  }

  function clipValues() {
    let l = Math.max(0, left.x)
    let r = Math.max(0, right.x)
    if (trackWidth > 0 && l + r > trackWidth) {
      const excess = (l + r - trackWidth) / 2
      l = Math.max(0, l - excess)
      r = Math.max(0, r - excess)
    }
    return { left: l, right: r }
  }

  function inspect() {
    const clip = clipValues()
    const target = insets[index] ?? { left: 0, right: 0 }
    return {
      index,
      count: insets.length,
      trackWidth,
      settled,
      left: clip.left,
      right: clip.right,
      rawLeft: left.x,
      rawRight: right.x,
      velLeft: left.v,
      velRight: right.v,
      targetLeft: target.left,
      targetRight: target.right,
    }
  }

  return { select, resize, setSpring, step, inspect }
}

// Keep the spring's actual target even when an unmanaged control has no
// selected DOM attribute or its panel is hidden during a preference change.
function followSpring(state, motion, paint) {
  const tick = (dt) => {
    const frame = state.step(dt)
    paint(frame)
    return frame.settled
  }
  const render = (frame) => {
    paint(frame)
    if (frame.settled) cancelSpringTask(tick)
    else runSprings(tick)
  }
  const onMotion = () => {
    if (motion.matches) render(state.select(state.inspect().index, { snap: true }))
  }
  motion.addEventListener('change', onMotion)
  return {
    render,
    destroy() {
      cancelSpringTask(tick)
      motion.removeEventListener('change', onMotion)
    },
  }
}

// Copy a choice's own icons and label into the ink so the selected pill shows
// the same crisp content in inverse. Copies are decorative: no ids, no names.
function mirror(button) {
  const span = document.createElement('span')
  span.append(...[...button.childNodes].map((child) => child.cloneNode(true)))
  for (const node of span.querySelectorAll('[id]')) node.removeAttribute('id')
  for (const node of span.querySelectorAll('svg, img')) node.setAttribute('aria-hidden', 'true')
  return span
}

/**
 * Wire any `.mb-segment` (2, 3, or N buttons) with an interruptible 240Hz
 * spring selection capsule (`.mb-segment-ink`) that mirrors each choice's
 * label and icons, measures variable widths (and wrapped rows), follows corner
 * radius from sharp (0px) through pill, supports keyboard navigation, and
 * shifts to a calm opacity settle under reduced motion.
 */
export function mountSegment(container, {
  spring: initialSpring = DEFAULT_SPRING,
  onSelect,
  manageSelection = false,
  getSelectedIndex,
} = {}) {
  const buttons = [...container.querySelectorAll(':scope > button')]
  if (!buttons.length) {
    return { select() {}, sync() {}, setSpring() {}, getIndex: () => 0, inspect: () => null, destroy() {} }
  }
  let ink = container.querySelector(':scope > .mb-segment-ink')
  let createdInk = false
  if (!ink) {
    ink = document.createElement('div')
    ink.className = 'mb-segment-ink'
    ink.setAttribute('aria-hidden', 'true')
    for (const btn of buttons) ink.append(mirror(btn))
    container.append(ink)
    createdInk = true
  }

  const motion = reducedMotion()
  const scroller = container.parentElement?.classList.contains('mb-segment-scroll') ? container.parentElement : null
  const pin = pinFrame(ink)
  // Each copy is pinned over its button, so consumer padding, widths or
  // wrapping on the buttons alone can never misalign the inverse label.
  const copies = ink.children.length === buttons.length ? [...ink.children].map((copy) => ({ copy, pin: pinFrame(copy) })) : []
  const isTablist = container.getAttribute('role') === 'tablist' || buttons.some((b) => b.getAttribute('role') === 'tab')

  const syncScroll = () => {
    if (!scroller) return
    const max = scroller.scrollWidth - scroller.clientWidth
    scroller.toggleAttribute('data-overflow-start', max > 6 && scroller.scrollLeft > 6)
    scroller.toggleAttribute('data-overflow-end', max > 6 && scroller.scrollLeft < max - 6)
  }

  const readSelected = () => {
    if (typeof getSelectedIndex === 'function') return getSelectedIndex()
    const bySelected = buttons.findIndex((b) => b.getAttribute('aria-selected') === 'true')
    if (bySelected >= 0) return bySelected
    const byCurrent = buttons.findIndex((b) => b.getAttribute('aria-current') === 'page')
    if (byCurrent >= 0) return byCurrent
    const byPressed = buttons.findIndex((b) => b.getAttribute('aria-pressed') === 'true')
    return byPressed >= 0 ? byPressed : 0
  }

  // Rows are measured with the widths, so a wrapped bar keeps the pill on the
  // chosen button's line while the spring carries it across.
  let rows = buttons.map(() => ({ top: 0, bottom: 0 }))
  const measure = () => {
    if (container.offsetParent === null || !ink.offsetWidth) return null
    const base = ink.offsetLeft
    const height = ink.offsetHeight
    rows = buttons.map((b) => {
      const top = Math.max(0, b.offsetTop - ink.offsetTop)
      return { top, bottom: Math.max(0, height - top - b.offsetHeight) }
    })
    container.toggleAttribute('data-wrapped', rows.some((row) => row.top > 1))
    if (copies.length) ink.setAttribute('data-measured', '')
    copies.forEach(({ pin: frame }, i) => {
      const b = buttons[i]
      frame.set({ transform: `translate(${b.offsetLeft - base}px, ${rows[i].top}px)`, width: b.offsetWidth + 'px', height: b.offsetHeight + 'px' })
    })
    return buttons.map((b) => ({ left: b.offsetLeft - base, width: b.offsetWidth }))
  }

  const state = createSegmentState(measure() ?? buttons.map((_, i) => ({ left: i * 84, width: 84 })), initialSpring, readSelected())
  let fadeAnim

  const clipFor = (snap) => {
    // The chosen button owns the pill's corners; a wrapped ink layer is square.
    const radius = getComputedStyle(buttons[snap.index] ?? ink).borderTopLeftRadius || '9999px'
    const row = rows[snap.index] ?? { top: 0, bottom: 0 }
    return `inset(${row.top}px ${snap.right.toFixed(2)}px ${row.bottom}px ${snap.left.toFixed(2)}px round ${radius})`
  }

  const follower = followSpring(state, motion, (frame) => {
    if (frame.trackWidth > 0) pin.set({ clipPath: clipFor(frame) })
  })

  function applyDomSelection(idx) {
    if (!manageSelection) return
    buttons.forEach((btn, i) => {
      const on = i === idx
      if (isTablist) {
        btn.setAttribute('aria-selected', String(on))
        btn.tabIndex = on ? 0 : -1
      } else {
        btn.setAttribute('aria-current', on ? 'page' : 'false')
        if (!on) btn.removeAttribute('aria-current')
      }
    })
  }

  function sync(snap = false) {
    const boxes = measure()
    syncScroll()
    if (!boxes) return
    state.resize(boxes)
    follower.render(state.select(readSelected(), { snap: snap || motion.matches }))
  }

  function select(idx, { snap = false, focus = false, keyboard = false, silent = false } = {}) {
    const boxes = measure()
    if (boxes) {
      const prev = state.inspect()
      if (Math.abs(boxes.reduce((m, b) => Math.max(m, b.left + b.width), 0) - prev.trackWidth) > 0.5) {
        state.resize(boxes)
      }
    }
    applyDomSelection(idx)
    const instant = snap || motion.matches || keyboard
    follower.render(state.select(idx, { snap: instant }))
    const chosen = buttons[state.inspect().index]
    if (scroller && typeof chosen?.scrollIntoView === 'function') {
      chosen.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: instant ? 'instant' : 'smooth' })
      syncScroll()
    }
    if (motion.matches && !snap && typeof ink.animate === 'function') {
      fadeAnim?.cancel()
      fadeAnim = ink.animate([{ opacity: 0.78 }, { opacity: 1 }], { duration: 130, easing: 'ease-out' })
    }
    if (focus) chosen?.focus()
    if (!silent && typeof onSelect === 'function') {
      onSelect(state.inspect().index, { button: chosen, keyboard })
    }
  }

  const onClick = (event) => {
    const btn = event.target.closest('button')
    const idx = buttons.indexOf(btn)
    if (idx < 0) return
    if (manageSelection) select(idx, { keyboard: false })
  }

  const onKeyDown = (event) => {
    if (!manageSelection) return
    const current = readSelected()
    const map = { ArrowRight: current + 1, ArrowLeft: current - 1, Home: 0, End: buttons.length - 1 }
    if (!(event.key in map)) return
    event.preventDefault()
    const next = (map[event.key] + buttons.length) % buttons.length
    select(next, { focus: true, keyboard: true })
  }

  if (manageSelection) {
    container.addEventListener('click', onClick)
    container.addEventListener('keydown', onKeyDown)
  }

  const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => sync(true)) : null
  ro?.observe(container)
  if (scroller) {
    ro?.observe(scroller)
    scroller.addEventListener('scroll', syncScroll, { passive: true })
    scroller.addEventListener('scrollend', syncScroll, { passive: true })
  }
  sync(true)

  return {
    select,
    sync,
    setSpring(cfg) {
      state.setSpring(cfg)
    },
    getIndex: () => state.inspect().index,
    inspect: () => state.inspect(),
    destroy() {
      follower.destroy()
      fadeAnim?.cancel()
      pin.clear()
      copies.forEach(({ pin: frame }) => frame.clear())
      ink.removeAttribute('data-measured')
      container.removeAttribute('data-wrapped')
      if (scroller) {
        scroller.removeEventListener('scroll', syncScroll)
        scroller.removeEventListener('scrollend', syncScroll)
        scroller.removeAttribute('data-overflow-start')
        scroller.removeAttribute('data-overflow-end')
      }
      ro?.disconnect()
      if (manageSelection) {
        container.removeEventListener('click', onClick)
        container.removeEventListener('keydown', onKeyDown)
      }
      if (createdInk) ink.remove()
    },
  }
}

/**
 * Spring-tracked sliding underline indicator for horizontal tab rows (`.mb-tabs` / `.cx-tabs`).
 */
export function mountTabs(nav, { spring: initialSpring = DEFAULT_SPRING, onSelect } = {}) {
  const items = [...nav.querySelectorAll('a, button')]
  if (!items.length) return { select() {}, sync() {}, setSpring() {}, destroy() {} }
  nav.classList.add('mb-tabs-live')
  let bar = nav.querySelector(':scope > .mb-tabs-bar')
  let created = false
  if (!bar) {
    bar = document.createElement('span')
    bar.className = 'mb-tabs-bar'
    bar.setAttribute('aria-hidden', 'true')
    nav.append(bar)
    created = true
  }
  const motion = reducedMotion()
  const pin = pinFrame(bar)
  const readActive = () => Math.max(0, items.findIndex((n) => n.getAttribute('aria-current') === 'page' || n.getAttribute('aria-selected') === 'true'))
  const measure = () => {
    if (nav.offsetParent === null || !nav.clientWidth) return null
    return items.map((item) => ({ left: item.offsetLeft, width: item.offsetWidth, top: item.offsetTop + item.offsetHeight - 2 }))
  }
  let tops = items.map(() => 42)
  const updateBoxes = () => {
    const boxes = measure()
    if (!boxes) return null
    tops = boxes.map((b) => b.top)
    return boxes
  }
  const state = createSegmentState(updateBoxes() ?? items.map((_, i) => ({ left: i * 72, width: 72 })), initialSpring, readActive())

  const follower = followSpring(state, motion, (snap) => {
    const width = Math.max(0, snap.trackWidth - snap.left - snap.right)
    if (!snap.trackWidth) return
    const y = tops[snap.index] ?? Math.max(0, nav.clientHeight - 2)
    pin.set({ transform: `translate(${snap.left.toFixed(2)}px, ${y.toFixed(2)}px) scaleX(${(width / snap.trackWidth).toFixed(4)})` })
  })
  function sync(snap = false) {
    const boxes = updateBoxes()
    if (!boxes) return
    state.resize(boxes)
    follower.render(state.select(readActive(), { snap: snap || motion.matches }))
  }
  function select(idx, { snap = false } = {}) {
    items.forEach((n, i) => {
      if (i === idx) n.setAttribute('aria-current', 'page')
      else n.removeAttribute('aria-current')
    })
    const boxes = updateBoxes()
    if (boxes) {
      const total = boxes.reduce((m, b) => Math.max(m, b.left + b.width), 0)
      if (Math.abs(total - state.inspect().trackWidth) > 0.5) state.resize(boxes)
    }
    follower.render(state.select(idx, { snap: snap || motion.matches }))
    if (typeof onSelect === 'function') onSelect(idx, items[idx])
  }
  const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => sync(true)) : null
  ro?.observe(nav)
  sync(true)
  return {
    select,
    sync,
    setSpring: (cfg) => state.setSpring(cfg),
    destroy() {
      follower.destroy()
      pin.clear()
      ro?.disconnect()
      if (created) bar.remove()
    },
  }
}

/**
 * Interruptible WAAPI content swapper. Only one panel is ever painted: reveal()
 * unmounts the outgoing panel before the incoming one settles in with opacity
 * and a short directional shift. A new call cancels any settle in flight.
 * Reduced motion swaps at once (reveal) or uses a calm opacity settle (play).
 */
export function createSwapper(node) {
  let active
  const motion = reducedMotion()
  function cancel() {
    motion.removeEventListener('change', cancel)
    active?.cancel()
    active = undefined
  }
  function settle(target, frames, options) {
    const animation = target.animate(frames, options)
    active = animation
    motion.addEventListener('change', cancel)
    animation.onfinish = animation.oncancel = () => {
      if (active !== animation) return
      motion.removeEventListener('change', cancel)
      active = undefined
    }
  }
  const shift = (direction, px) => direction < 0 ? 'translateX(-' + px + 'px)' : direction > 0 ? 'translateX(' + px + 'px)' : 'translateY(' + Math.round(px * 0.6) + 'px)'
  return {
    // Replace the panel, then settle the newcomer in. Passing the panel that
    // is already settling in lets it finish; any other panel interrupts it.
    reveal(next, { direction = 1, duration = 320 } = {}) {
      if (node.firstElementChild === next && node.childElementCount === 1) return
      cancel()
      node.replaceChildren(next)
      if (typeof next.animate !== 'function' || motion.matches || !(duration > 0)) return
      const ms = Math.max(80, Math.min(600, Number(duration) || 320))
      settle(next, [{ opacity: 0, transform: shift(direction, 12) }, { opacity: 1, transform: 'none' }], { duration: ms, easing: EASE_OUT })
    },
    play({ direction = 0, duration = 200 } = {}) {
      cancel()
      if (!node || typeof node.animate !== 'function' || duration <= 0) return
      const ms = Math.max(80, Math.min(360, Number(duration) || 200))
      if (motion.matches) settle(node, [{ opacity: 0.65 }, { opacity: 1 }], { duration: Math.min(140, ms), easing: 'ease-out' })
      else settle(node, [{ opacity: 0.45, transform: shift(direction, 10) }, { opacity: 1, transform: 'none' }], { duration: ms, easing: EASE_OUT })
    },
    cancel,
  }
}

export const FLOW_STATUSES = Object.freeze(['idle', 'waiting', 'done', 'error', 'empty'])

/**
 * Deterministic, interruptible async interaction lifecycle state machine.
 * Handles waiting, completion, failure, empty results, cancellation, recovery,
 * and returning to idle with monotonic generation tokens so stale out-of-order
 * resolutions can never overwrite a newer user intent.
 */
export function createFlowMachine({ initial = 'idle', onChange } = {}) {
  const validInitial = FLOW_STATUSES.includes(initial) ? initial : 'idle'
  let status = validInitial
  let prevStable = validInitial === 'waiting' ? 'idle' : validInitial
  let prevError = ''
  let gen = 0
  let attempt = 0
  let failures = 0
  let interrupted = 0
  let message = ''
  let payload = null
  let lastError = ''

  const snapshot = () => ({
    status,
    busy: status === 'waiting',
    gen,
    attempt,
    failures,
    interrupted,
    firstPass: status === 'done' && attempt === 1 && failures === 0 && interrupted === 0,
    message,
    payload,
    lastError,
  })

  const emit = () => {
    const snap = snapshot()
    if (typeof onChange === 'function') onChange(snap)
    return snap
  }

  return {
    snapshot,
    /** Begin a waiting operation. Supersedes any in-flight waiting attempt cleanly. */
    begin(nextMessage = 'Working…', nextPayload = null) {
      if (status === 'waiting') {
        interrupted += 1
      } else {
        if (status === 'done' || status === 'empty') {
          attempt = 0
          failures = 0
          interrupted = 0
          prevError = ''
        } else {
          prevError = lastError
        }
        prevStable = status
      }
      gen += 1
      attempt += 1
      status = 'waiting'
      message = String(nextMessage ?? '')
      payload = nextPayload
      lastError = ''
      return { gen, state: emit() }
    },
    /** Commit a successful completion only if `token` still matches the active generation. */
    succeed(token, nextMessage = 'Done.', nextPayload = null) {
      if (token !== gen || status !== 'waiting') return false
      status = 'done'
      prevStable = 'done'
      prevError = ''
      message = String(nextMessage ?? '')
      payload = nextPayload
      lastError = ''
      emit()
      return true
    },
    /** Commit an error state only if `token` still matches the active generation. */
    fail(token, errorMessage = 'Something went wrong.', nextPayload = null) {
      if (token !== gen || status !== 'waiting') return false
      failures += 1
      status = 'error'
      prevStable = 'error'
      lastError = String(errorMessage ?? '')
      prevError = lastError
      message = lastError
      payload = nextPayload
      emit()
      return true
    },
    /** Commit an empty result (from a matching waiting generation, or directly when `token === null`). */
    empty(token, nextMessage = 'No results.', nextPayload = null) {
      if (token !== null && (token !== gen || status !== 'waiting')) return false
      if (token === null) {
        if (status === 'waiting') interrupted += 1
        gen += 1
      }
      status = 'empty'
      prevStable = 'empty'
      prevError = ''
      message = String(nextMessage ?? '')
      payload = nextPayload
      lastError = ''
      emit()
      return true
    },
    /** Cancel an in-flight waiting operation and return to the prior stable state. */
    cancel(nextMessage = 'Cancelled.') {
      if (status !== 'waiting') return false
      gen += 1
      interrupted += 1
      status = prevStable === 'waiting' ? 'idle' : prevStable
      lastError = status === 'error' ? prevError : ''
      message = status === 'error' && prevError ? prevError : String(nextMessage ?? '')
      emit()
      return true
    },
    /** Recover from error or empty by returning cleanly to idle (cancels any active wait). */
    recover(nextMessage = '') {
      gen += 1
      status = 'idle'
      prevStable = 'idle'
      prevError = ''
      attempt = 0
      failures = 0
      interrupted = 0
      message = String(nextMessage ?? '')
      payload = null
      lastError = ''
      return emit()
    },
    /** Reset back to initial idle state, invalidating any pending tokens. */
    reset() {
      gen += 1
      status = 'idle'
      prevStable = 'idle'
      prevError = ''
      attempt = 0
      failures = 0
      interrupted = 0
      message = ''
      payload = null
      lastError = ''
      return emit()
    },
  }
}
