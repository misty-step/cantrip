// Synthetic examples. No microphone, provider calls, or application storage.
;(() => {
  const site = '../../site/cantrip/'
  const icons = '../../assets/icons/'
  const image = (name, alt = '', size = 32) =>
    `<img src="${site}${name}" alt="${alt}" width="${size}" height="${size}">`
  const wordmark = `<span class="k-wordmark">${image('currents.svg')}Cantrip</span>`
  const art = `<img class="k-day" src="${site}paper.png" width="960" height="248" alt="">
               <img class="k-night" src="${site}horizon.png" width="960" height="248" alt="">`
  const palette = [
    ['Canvas', '#ECE7DB', '#0E1115'],
    ['Surface', '#F3EFE5', '#13171C'],
    ['Ink', '#1B1A16', '#ECE8DE'],
    ['Secondary', '#5E5A4F', '#9AA2AB'],
    ['Vermilion', '#D23F1E', '#E85B3A'],
    ['Accent text', '#BB381B', '#E85B3A'],
  ]
  const segments = (id, label, items, selected = 0) => `
    <div class="k-choice" role="group" data-choice="${id}" aria-label="${label}">
      ${items.map((item, i) => `<button type="button" aria-pressed="${i === selected}">${item}</button>`).join('')}
    </div>`

  function printProof(el) {
    if (!window.drawVoice) return
    el.insertAdjacentHTML(
      'beforeend',
      `
      <section class="k-print" aria-labelledby="k-proof">
        <div class="k-caption">
          <h3 id="k-proof">Proof the print</h3>
          ${segments('ink', 'Print technique', ['Dither', 'Engraving', 'Halftone', 'Stipple'])}
        </div>
        <div class="k-sheet">
          <canvas width="2304" height="368" role="img" aria-label="Voice printed on light ground"></canvas>
          <canvas width="2304" height="368" role="img" aria-label="Voice printed on dark ground"></canvas>
        </div>
        <div class="k-files">
          <a download>Light PNG</a>
          <a download>Dark PNG</a>
        </div>
      </section>`,
    )
    const buttons = el.querySelectorAll('[data-choice=ink] button')
    const links = el.querySelectorAll('.k-print a')
    function render(direction) {
      buttons.forEach((b, i) => b.setAttribute('aria-pressed', i === direction))
      el.querySelectorAll('.k-print canvas').forEach((canvas, i) => {
        const { width, height } = canvas
        const ctx = canvas.getContext('2d')
        ctx.fillStyle = palette[0][i + 1]
        ctx.fillRect(0, 0, width, height)
        window.drawVoice(ctx, {
          width,
          height,
          time: 1.15,
          phase: 'listening',
          direction,
          light: i === 0,
          level: 0.49,
          reduced: true,
        })
        links[i].download =
          `cantrip-${buttons[direction].textContent.toLowerCase()}-${i ? 'dark' : 'light'}.png`
        links[i].href = canvas.toDataURL('image/png')
      })
    }
    buttons.forEach((button, i) => (button.onclick = () => render(i)))
    render(window.studioDirection?.() ?? 0)
  }

  function brand(el) {
    el.innerHTML = `
      <section class="k-cover k-sheet" aria-label="Cantrip signature">
        <div>${wordmark}<p>Say it <em>once.</em></p></div>
        <div class="k-cover-art">${art}</div>
      </section>
      <div class="k-spread">
        <section aria-labelledby="k-size">
          <h3 id="k-size">Three currents</h3>
          <p>One C, from the menu bar to the Dock. Try it at actual size.</p>
          <div class="k-mark-proof k-sheet">
            <div data-mark>${image('currents.svg', 'Cantrip mark', 96)}</div>
            <div data-mark>${image('mark.svg', 'Cantrip app tile', 96)}</div>
          </div>
          <label class="k-inline">Mark size <input type="range" min="16" max="128" step="4" value="96">
            <output>96 px</output></label>
          <div class="k-files">
            <a href="${site}currents.svg" download>Mark SVG</a>
            <a href="${site}mark.svg" download>Tile SVG</a>
            <a href="${icons}cantrip-app.icns" download>Mac icon</a>
          </div>
        </section>
        <section aria-labelledby="k-type">
          <h3 id="k-type">Type in use</h3>
          <p>Try a title, a control and a reading in the same space.</p>
          <div class="k-types">
            <label>Instrument Serif <span>Display</span>
              <input class="k-title-test" value="Keep the original." aria-label="Instrument Serif sample"></label>
            <label>IBM Plex Sans <span>Interface</span>
              <input value="Retry from the saved transcript" aria-label="IBM Plex Sans sample"></label>
            <label>IBM Plex Mono <span>Measures</span>
              <input class="k-meter" value="00:18:42   16 kHz   24.8 MB" aria-label="IBM Plex Mono sample"></label>
          </div>
        </section>
      </div>
      <section class="k-palette" aria-labelledby="k-colors">
        <div class="k-caption"><h3 id="k-colors">Ink &amp; ground</h3>
          <output aria-live="polite">Choose a swatch to copy its hex value.</output></div>
        ${['Light', 'Dark']
          .map(
            (name, i) => `<div class="k-swatches" data-tone="${i}">
          <h4>${name}</h4>
          ${palette
            .map(
              (
                row,
              ) => `<button type="button" data-hex="${row[i + 1]}" aria-label="Copy ${name} ${row[0]} ${row[i + 1]}">
            <i style="background:${row[i + 1]}"></i><strong>${row[0]}</strong><span class="k-meter">${row[i + 1]}</span>
          </button>`,
            )
            .join('')}</div>`,
          )
          .join('')}
        <div class="k-files">
          <a href="${site}manaburn/roles.json" download>Manaburn tokens</a>
          <a href="${site}paper.png" download>Light print</a>
          <a href="${site}horizon.png" download>Dark print</a>
        </div>
      </section>`
    printProof(el)
    const slider = el.querySelector('[type="range"]')
    slider.oninput = () => {
      el.querySelectorAll('[data-mark] img').forEach(
        (img) => (img.width = img.height = Number(slider.value)),
      )
      slider.nextElementSibling.value = slider.value + ' px'
    }
    const output = el.querySelector('.k-palette output')
    let copyId = 0
    el.querySelectorAll('[data-hex]').forEach((button) => {
      button.onclick = async () => {
        const id = ++copyId
        const hex = button.dataset.hex
        try {
          await navigator.clipboard.writeText(hex)
          if (id === copyId) output.value = `Copied ${hex}`
        } catch {
          if (id !== copyId) return
          output.value = 'Press ⌘C or Ctrl+C to copy the selected value.'
          const selection = getSelection()
          selection.removeAllRanges()
          selection.selectAllChildren(button.querySelector('span'))
        }
      }
    })
  }

  const toggle = (id, title, note, checked) => `<label class="k-switch">
    <span><strong>${title}</strong><small>${note}</small></span>
    <input type="checkbox" role="switch" name="${id}" ${checked ? 'checked' : ''}>
    </label>`
  const prompts = [
    'Remove false starts. Keep the wording.',
    'Make the request clear and direct. Preserve the reason.',
  ]
  const sample = {
    raw: 'Um can we move the rehearsal to Thursday so the team has another day to listen to the mix',
    clean: 'Can we move the rehearsal to Thursday so the team has another day to listen to the mix?',
    elevate: 'Can we move the rehearsal to Thursday? That gives the team an extra day to review the mix.',
  }
  const excerpts = [
    ['00:00', 'We have a first mix ready for review.'],
    ['00:12', 'Can we move the rehearsal to Thursday?'],
    ['00:19', 'That gives us another day to listen. I’ll update the calendar.'],
  ]

  function general() {
    return `<div class="k-ready"><div><h3>Ready</h3><p>Hold <kbd>⌥</kbd> to dictate</p></div><div>${art}</div></div>
      <div class="k-line"><strong>Paste as</strong>${segments('style', 'Output', ['Audio', 'Raw', 'Clean', 'Elevate'], 3)}</div>
      <div class="k-duo">
        ${toggle('speech', 'Cloud transcription', 'Send audio for recognition.', true)}
        ${toggle('edit', 'Cloud editing', 'Send text for editing.', true)}
      </div>
      <details class="k-details"><summary>Prompts and reasoning</summary>
        <div class="k-line"><strong>Instructions</strong>${segments('prompt', 'Edit prompt', ['Clean', 'Elevate'], 1)}</div>
        <textarea aria-label="Sample instructions" rows="3">${prompts[1]}</textarea>
        <div class="k-line"><label>Reasoning <select aria-label="Reasoning effort">
          <option>Model default</option><option>Low</option><option>Medium</option><option>High</option>
        </select></label>
        <button type="button" data-default>Use default</button></div>
        <p>Drafts stay in this preview. The example uses preset text.</p>
      </details>
      <div class="k-line k-foot"><span>Offline backup ready</span>
        <span role="img" aria-label="Seven days of recording, 86 minutes" class="k-bars">
        ${[5, 12, 4, 25, 19, 6, 15].map((n) => `<i style="height:${n}px"></i>`).join('')}</span></div>`
  }

  function history() {
    return `<div class="k-line k-strip"><h3>Rehearsal</h3><span class="k-meter">00:08</span></div>
      <div class="k-history">
        <div class="k-line">${segments('version', 'Take version', ['Result', 'Transcript'])}
          <span class="k-note" data-profile></span></div>
        <p class="k-quote" data-words></p>
        <p class="k-meter">Cantrip.wav · 00:08</p>
      </div>
      <div class="k-line k-retry"><span role="status" data-note></span>
        <button class="k-ink" data-retry type="button">Retry edit</button></div>`
  }

  function meetings() {
    return `<div class="k-line k-strip"><h3>Mix review</h3><span class="k-meter">00:26</span></div>
      <div class="k-excerpts" role="group" aria-label="Select transcript position">
      ${excerpts
        .map(
          ([stamp, text], i) => `<button type="button" aria-pressed="${i === 0}">
        <span class="k-meter">${stamp}</span><span>${text}</span></button>`,
        )
        .join('')}
      </div>
      <div class="k-inline k-position"><output>00:00</output><progress max="26" value="0" aria-label="Selected position"></progress>00:26</div>
      ${toggle('offer', 'Offer to record meetings', 'Ask before starting a recording.', false)}`
  }

  function samples() {
    const labels = [
      'Start a take',
      'Mic goes quiet',
      'Split recording',
      'Rewrite',
      'Save WAV',
      'Finished',
      'Backup editor',
      'Action needed',
    ]
    const phases = [
      'listening',
      'silent',
      'transcribing',
      'editing',
      'saving',
      'success',
      'backup',
      'error',
    ]
    return `<section class="k-captions" aria-labelledby="k-reference">
      <div class="k-caption"><h3 id="k-reference">At a glance</h3>
        <p>One caption line through the whole take.</p></div>
      <div class="k-samples">${phases
        .map(
          (phase, i) =>
            `<div><span class="k-sample-label">${labels[i]}</span><div class="k-sample">
          ${window.caption(phase, { mode: 'Elevate', seconds: i < 2 ? 81 : 8, part: 1, total: 2 })}
        </div></div>`,
        )
        .join('')}</div>
      </section>`
  }

  function nativeReferences(el) {
    const scenes = {
      'parts-transcribing': 'Transcribing',
      'parts-editing': 'Editing',
      'no-audio': 'No audio',
      onboarding: 'Welcome',
      permissions: 'Access',
      ready: 'Ready',
      settings: 'General',
      advanced: 'More settings',
      'cloud-picker': 'Speech model',
      'cleanup-picker': 'Editor',
      prompts: 'Prompts',
      'history-audio': 'Saved audio',
      'history-fallback': 'Recovery',
      meetings: 'Meetings',
    }
    el.insertAdjacentHTML(
      'beforeend',
      `
      <section class="k-native">
        <div class="k-caption"><h3>From the Mac app</h3>
          <p>Native renders with sample data. Open any frame at full resolution.</p>
        </div>
        ${segments('native', 'Native screen', Object.values(scenes))}
        <div class="k-native-frame"></div>
      </section>`,
    )
    const frame = el.querySelector('.k-native-frame')
    const buttons = el.querySelectorAll('[data-choice=native] button')
    function select(id) {
      buttons.forEach((b, i) => b.setAttribute('aria-pressed', i === id))
      const scene = Object.keys(scenes)[id]
      frame.innerHTML = ['light', 'dark']
        .map((ground) => {
          const file = '../../tests/golden/rune-cantrip-' + scene + '-' + ground + '.png'
          return `<a href="${file}" target="_blank" rel="noopener"><img src="${file}" alt="${scenes[scene]} in ${ground} mode"></a>`
        })
        .join('')
    }
    buttons.forEach((b, i) => (b.onclick = () => select(i)))
    select(0)
  }

  function components(el) {
    el.innerHTML = `
      <div class="k-play">
        <div class="k-app k-sheet">
          <header>${wordmark}${segments('page', 'Sample app', ['General', 'History', 'Meetings'])}</header>
          <div data-page>${general()}</div>
          <div data-page hidden>${history()}</div>
          <div data-page hidden>${meetings()}</div>
        </div>
        <aside>
          <h3>Try a take</h3>
          <p>Change the settings, then follow a sample through History. Your microphone stays off.</p>
          <label>Scenario <select name="scenario">
            <option value="ok">All available</option>
            <option value="backup">Primary at limit</option>
            <option value="error" selected>Editor unavailable</option>
            <option value="offline">Offline</option>
          </select></label>
          <dl><dt>Speech</dt><dd data-speech></dd><dt>Editing</dt><dd data-editor></dd>
            <dt>Output</dt><dd data-output></dd></dl>
          <button type="button" data-run class="k-ink">Run sample</button>
          <p role="status" data-hint></p>
        </aside>
      </div>${samples()}`

    const get = (s) => el.querySelector(s)
    const field = (name) => get(`[name="${name}"]`)
    const group = (name) => get(`[data-choice="${name}"]`)
    const pages = el.querySelectorAll('[data-page]')
    const pressed = (btn) =>
      [...btn.parentElement.children].forEach((el) => el.setAttribute('aria-pressed', el === btn))
    function choose(name, onSelect) {
      const select = (index) => {
        pressed(group(name).children[index])
        onSelect(index)
      }
      Array.from(group(name).children).forEach((b, i) => (b.onclick = () => select(i)))
      return select
    }
    const showPage = choose('page', (index) => pages.forEach((p, i) => (p.hidden = i !== index)))
    const drafts = prompts.map((text) => ({ text, effort: 0 }))
    const prompt = get('textarea')
    const reasoning = get('.k-details select')
    let active = 1
    const editPrompt = choose('prompt', (index) => {
      active = index
      prompt.value = drafts[active].text
      reasoning.selectedIndex = drafts[active].effort
    })
    prompt.oninput = () => (drafts[active].text = prompt.value)
    reasoning.onchange = () => (drafts[active].effort = reasoning.selectedIndex)
    get('[data-default]').onclick = () => (prompt.value = drafts[active].text = prompts[active])

    function route() {
      const mode = group('style').querySelector('[aria-pressed=true]').textContent
      const scenario = field('scenario').value
      const offline = scenario === 'offline'
      const audio = mode === 'Audio'
      const edit = !audio && mode !== 'Raw'
      const cloud = edit && field('edit').checked && !offline
      const failed = edit && scenario === 'error'
      const backup = cloud && scenario === 'backup'
      const speech = audio ? 'Skipped' : field('speech').checked && !offline ? 'Gemini' : 'Parakeet · local'
      const editor = !edit
        ? 'Skipped'
        : failed
          ? 'Unavailable'
          : !cloud
            ? 'On device'
            : backup
              ? 'Backup model'
              : 'Primary model'
      return { mode, audio, edit, failed, backup, speech, editor }
    }

    function update() {
      const take = route()
      get('[data-speech]').textContent = take.speech
      get('[data-editor]').textContent = take.editor
      get('[data-output]').textContent = take.failed ? 'Raw transcript' : take.mode
      get('[data-hint]').textContent = take.failed
        ? 'Try recovering the edit from the saved transcript.'
        : ''
    }
    choose('style', (i) => {
      if (i > 1) editPrompt(i - 2)
      update()
    })
    field('speech').onchange = field('edit').onchange = field('scenario').onchange = update
    update()
    let saved
    const showVersion = choose('version', (i) => {
      const version = i || saved.failed ? 'raw' : saved.mode.toLowerCase()
      get('[data-words]').textContent = saved.audio ? 'Audio file saved.' : sample[version]
    })
    function renderHistory(retried = false) {
      showVersion(0)
      group('version').hidden = saved.audio || !saved.edit || saved.failed
      get('[data-profile]').textContent = saved.failed ? 'Transcript' : saved.mode
      get('[data-retry]').hidden = !saved.failed
      get('[data-note]').textContent = retried
        ? 'Edit recovered. The original transcript is still available.'
        : saved.failed
          ? 'The editor was unavailable. Recording and transcript saved.'
          : saved.backup
            ? 'The primary editor reached its limit. The backup finished your edit.'
            : saved.audio
              ? 'Ready to attach.'
              : !saved.edit
                ? 'Original transcript saved.'
                : saved.editor === 'On device'
                  ? 'Edited on this device.'
                  : 'Edited with the primary model.'
    }
    saved = route()
    renderHistory()
    get('[data-run]').onclick = () => {
      saved = route()
      renderHistory()
      showPage(1)
      get('[data-hint]').textContent = saved.failed
        ? 'The editor is back. Choose Retry edit in History.'
        : saved.edit
          ? 'Compare Result and Transcript in History.'
          : 'Your sample is saved in History.'
      const target = saved.failed ? get('[data-retry]') : group('page').children[1]
      target.focus()
    }
    get('[data-retry]').onclick = () => {
      saved.failed = false
      if (field('scenario').value === 'error') field('scenario').value = 'ok'
      update()
      renderHistory(true)
      get('[data-hint]').textContent = 'Compare the result with the original transcript.'
      group('version').children[0].focus()
    }
    el.querySelectorAll('.k-excerpts button').forEach((b, i) => {
      b.onclick = () => {
        pressed(b)
        get('.k-position output').value = excerpts[i][0]
        get('progress').value = Number(excerpts[i][0].slice(3))
      }
    })
  }

  window.mountKit = (root, view) => {
    const kit = document.createElement('div')
    kit.className = 'kit'
    root.replaceChildren(kit)
    if (view === 'brand') brand(kit)
    else {
      components(kit)
      nativeReferences(kit)
    }
  }
})()
