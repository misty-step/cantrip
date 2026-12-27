// Optional browser checks against a running Cantrip site. The static build
// and the byte-for-byte deployment check remain dependency-free.
import { strict as assert } from "node:assert"
import { chromium } from "playwright"

const base = new URL(process.argv[2])
const browser = await chromium.launch({ headless: !process.env.HEADED, channel: "chrome",
  args: ["--mute-audio", "--user-agent=Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/144.0 Safari/537.36 MistyStep-QA/1.0"] })
try {
  for (const width of [1280, 390, 1440]) {
    const mobile = width === 390
    const page = await browser.newPage({
      viewport: { width, height: mobile ? 844 : 900 },
      colorScheme: mobile ? "dark" : "light",
      reducedMotion: "reduce",
    })
    // Position the control before measuring. Anchor links and navigation
    // between pages are deliberate moves, never part of this assertion.
    async function inPlace(control) {
      await control.scrollIntoViewIfNeeded()
      const position = () => page.evaluate(() => [performance.timeOrigin, scrollX, scrollY])
      const before = await position()
      await control.click()
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
      assert.deepEqual(await position(), before, `${control} reloaded or moved the page`)
    }
    const errors = []
    page.on("pageerror", error => errors.push(error.message))
    const fits = async () => assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    await page.goto(base.href)
    await page.waitForSelector(".print .voice:visible")
    await fits()
    await page.evaluate(() => document.fonts.ready)
    for (const selector of [".transport time", ".clip-controls time"]) {
      const widths = await page.locator(selector).evaluate(node => {
        const original = node.textContent
        const values = ["0", "1"].map(digit => {
          node.textContent = original.replace(/\d/g, digit)
          return node.getBoundingClientRect().width
        })
        node.textContent = original
        return values
      })
      assert.equal(widths[0], widths[1], "Changing the time moves the seek bar")
    }
    assert.equal(await page.locator(".print button").count(), 0)
    assert.equal(await page.getAttribute('footer a:has-text("Contact")', "href"), "mailto:hello@mistystep.io")
    assert.equal(await page.locator('footer a[href="terms.html"]').innerText(), "Terms of Service")

    // Follow live OS changes in System mode without reloading. The sample
    // controls must still work when decorative animation is disabled.
    const color = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)
    const original = await color()
    assert.equal(await page.getAttribute("#theme", "data-mode"), "system")
    await page.emulateMedia({ colorScheme: mobile ? "light" : "dark" })
    await page.waitForFunction(old => getComputedStyle(document.documentElement).backgroundColor !== old, original)
    await page.emulateMedia({ colorScheme: mobile ? "dark" : "light" })
    await page.waitForFunction(old => getComputedStyle(document.documentElement).backgroundColor === old, original)

    for (const selector of [".print", ".signature"]) {
      const canvas = page.locator(selector + " .voice")
      await canvas.scrollIntoViewIfNeeded()
      const frame = () => canvas.evaluate(el => el.toDataURL())
      const still = await frame()
      await page.waitForTimeout(140)
      assert.equal(still === await frame(), true, selector + " moves with Reduce Motion")
      await page.emulateMedia({ reducedMotion: "no-preference" })
      await page.waitForTimeout(250)
      assert.equal(still !== await frame(), true, selector + " did not animate")
      await page.emulateMedia({ reducedMotion: "reduce" })
      await page.waitForTimeout(140)
      assert.equal(still === await frame(), true, selector + " did not settle")
    }
    await page.evaluate(() => window.scrollTo(0, 0))
    const assets = await page.getAttribute('script[src$="/page.mjs"]', "src")
    assert.match(assets, /^assets\/[a-f0-9]{20}\/page\.mjs$/)
    const prefix = assets.slice(0, -"page.mjs".length)
    const previewLink = page.locator("figure .prompts")
    for (const [mode, file] of [
      ["light", "prompts-light.png"], ["dark", "prompts.png"], ["system", mobile ? "prompts.png" : "prompts-light.png"],
    ]) {
      await inPlace(page.locator("#theme"))
      assert.equal(await page.getAttribute("#theme", "data-mode"), mode)
      assert.equal(await previewLink.getAttribute("href"), prefix + file)
    }
    for (const [selector, button, seek] of [
      ["audio", ".listen", ".wave input"],
      ["video", ".clip-controls button", ".clip-controls input"],
    ]) {
      await inPlace(page.locator(button))
      await page.waitForFunction(tag => document.querySelector(tag).currentTime > 0, selector)
      await inPlace(page.locator(button))
      await page.locator(seek).press("End")
      await page.waitForFunction(tag => {
        const media = document.querySelector(tag)
        return media.paused && media.currentTime >= media.duration - 0.1
      }, selector)
    }
    await page.click(".clip-controls button")
    await page.waitForFunction(() => !document.querySelector("video").paused)
    for (const [state, scene] of [
      ["silent", "no-audio"], ["recognition", "parts-transcribing"], ["edit", "parts-editing"],
    ]) {
      await inPlace(page.locator(`label[for="${state}"]`))
      const preview = page.locator(`.stage .${state} img`)
      assert(await preview.isVisible())
      await preview.evaluate(image => image.decode())
      assert.equal(await preview.getAttribute("src"), prefix + scene + (mobile ? ".png" : "-light.png"))
      assert(await page.evaluate(() => document.querySelector("video").paused))
      await fits()
    }
    await page.locator("#edit").press("ArrowRight")
    assert(await page.isVisible("video"))
    for (const mode of ["raw", "elevate", "audio", "clean"]) {
      await inPlace(page.locator(`.modes [role="tab"][value="${mode}"]`))
      assert(await page.isVisible(`.result [data-mode="${mode}"]`))
      assert.equal(await page.isVisible("#demo .copy"), mode !== "audio")
    }

    await page.locator("#tab-clean").press("ArrowRight")
    assert(await page.locator("#tab-elevate[aria-selected=true]").isVisible())
    assert(await page.locator("#example-elevate").isVisible())
    await page.click('header a[href="#guide"]')
    for (const view of ["general", "models", "prompts", "history", "account", "meetings"]) {
      await inPlace(page.locator(`label[for="${view}"]`))
      const preview = page.locator(`figure .${view} img`)
      await preview.evaluate(image => image.decode())
      const bounds = await preview.boundingBox()
      assert(bounds && bounds.y >= 0 && bounds.y + bounds.height <= page.viewportSize().height, view)
    }
    await page.click('label[for="prompts"]')
    await inPlace(previewLink)
    await page.waitForSelector("dialog[open]")
    assert.equal(await page.locator("dialog img").getAttribute("src"), await previewLink.evaluate(link => link.href))
    await page.keyboard.press("Escape")
    await page.waitForSelector("dialog", { state: "hidden" })
    await page.goto(new URL("#record-a-meeting", base).href)
    await page.waitForSelector("#record-a-meeting[open]")
    for (const scene of ["meetings-setup", "meetings-live"]) {
      const preview = page.locator(`#record-a-meeting img[src^="${prefix}${scene}"]`)
      assert.equal(await preview.getAttribute("src"), prefix + scene + (mobile ? ".png" : "-light.png"))
      await preview.scrollIntoViewIfNeeded()
      await preview.evaluate(img => img.decode())
      await fits()
    }
    await page.goto(new URL("#linux", base).href)
    await page.waitForSelector("#linux[open]")
    for (const flag of await page.locator("pre code span").all()) {
      assert.equal(await flag.evaluate(node => node.getClientRects().length), 1, "command option wraps")
    }
    await page.click('header a[href="compare.html"]')
    await page.waitForSelector(".options [aria-current]")
    for (const link of await page.locator(".options a").all()) {
      await inPlace(link)
      assert.equal(await link.getAttribute("href"), "#" + await page.locator(".alternatives section:visible").getAttribute("id"))
    }
    await page.goBack()
    await page.waitForSelector("#aqua-voice:visible")
    await page.reload()
    await page.waitForSelector("#aqua-voice:visible")
    assert((await page.locator(".options").boundingBox()).y >= 0)
    await fits()
    await page.goto(new URL("releases.html", base).href)
    await page.waitForSelector("#theme")
    await fits()
    const tag = await page.locator("h1 em").innerText()
    const releases = "https://github.com/misty-step/cantrip/releases"
    const download = `${releases}/download/${tag}`
    const href = name => page.getByRole("link", { name, exact: true }).getAttribute("href")
    assert.equal(await href("Download Mac ZIP"), `${download}/cantrip-${tag}-aarch64-apple-darwin.zip`)
    assert.equal(await href("Download Linux tar.gz"), `${download}/cantrip-${tag}-x86_64-unknown-linux-gnu.tar.gz`)
    assert.equal(await href("Release notes"), `${releases}/tag/${tag}`)
    assert.equal(await href("Installation and rollback"), `${download}/INSTALL.md`)
    assert.equal(await href("SHA-256 checksums"), `${download}/SHA256SUMS`)
    assert.equal(await href("Build provenance"), `${download}/provenance.json`)
    assert.equal(await href("Signature bundle"), `${download}/cantrip.sigstore.json`)
    assert.equal(await href("Roll back to v3.8.2"), releases + "/tag/v3.8.2")

    await page.goto(new URL("404.html", base).href)
    await page.waitForSelector("#theme")
    await fits()
    for (const slug of ["privacy", "terms"]) {
      await page.locator(`footer a[href$="${slug}.html"]`).click()
      await page.waitForSelector(".policy article")
      assert.equal(await page.locator(".policy a[aria-current]").getAttribute("href"), slug + ".html")
      assert.equal(await page.locator(".policy a[href^='mailto:']").count(), 1)
      for (let i = 0; i < 3; i++) {
        const mode = await page.locator("#theme").getAttribute("data-mode")
        await page.locator("#theme").press("Enter")
        await page.waitForFunction(old => document.querySelector("#theme").dataset.mode !== old, mode)
        await fits()
      }
    }
    assert.deepEqual(errors, [])
    await page.close()
    console.log(`Passed motion, themes, media, guide, comparisons, policies, downloads and error page at ${width}px`)
  }
  // Hold both asynchronous operations open. Feedback should be synchronous,
  // even when a permission prompt or the first download takes much longer.
  const touch = await browser.newPage({ viewport: { width: 390, height: 844 },
    hasTouch: true, isMobile: true, reducedMotion: "reduce" })
  const beacons = []
  touch.on("request", r => { if (new URL(r.url()).pathname === "/api/t") beacons.push(r.method()) })
  let release
  const waiting = new Promise(resolve => { release = resolve })
  await touch.route("**/review.wav", async route => { await waiting; await route.continue() })
  await touch.goto(base.href)
  await touch.locator("#tab-raw").tap()
  await touch.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", { value: {
      writeText: text => new Promise(resolve => { window.copy = { text, resolve } }),
    } })
  })
  const copy = touch.locator("#demo .copy")
  await copy.tap()
  assert.equal(await copy.innerText(), "Copying…")
  assert.equal(await touch.evaluate(() => window.copy.text), await touch.locator("#example-raw").textContent())
  await touch.locator("#tab-clean").tap()
  await touch.locator("#tab-raw").tap()
  await touch.evaluate(() => window.copy.resolve())
  assert.equal(await copy.innerText(), "Copy text", "Stale clipboard feedback")
  await copy.tap()
  await touch.evaluate(() => window.copy.resolve())
  assert.equal(await copy.innerText(), "Copied")
  await touch.locator(".wave input").press("End")
  assert.match(await touch.locator(".transport time").innerText(), /^0:06 /)
  release()
  await touch.waitForFunction(() => document.querySelector("audio").currentTime > 6)
  await touch.locator(".listen").tap()
  await touch.waitForFunction(() => {
    const sample = document.querySelector("audio")
    return !sample.paused && sample.currentTime < 6
  })
  if (base.origin !== "https://cantrip.mistystep.io") assert.deepEqual(beacons, [])
  await touch.close()
  console.log("Passed pending copy, stale feedback, seek before download and replay on touch")

  const moving = await browser.newPage({ reducedMotion: "no-preference" })
  const transitionErrors = []
  moving.on("pageerror", error => transitionErrors.push(error.message))
  await moving.goto(base.href)
  await moving.waitForSelector(".print .voice:visible")
  for (const link of ['a[href="compare.html"]', 'a[href="releases.html"]', ".brand"]) {
    await moving.click("header " + link)
    await moving.waitForSelector("#theme")
  }
  await moving.waitForSelector(".print .voice:visible")
  assert.deepEqual(transitionErrors, [])
  await moving.close()
  console.log("Passed cross-page navigation with motion enabled")
  const plain = await browser.newPage({ javaScriptEnabled: false })
  await plain.goto(base.href)
  assert(await plain.isVisible(".print picture"))
  assert(await plain.isVisible(".signature img"))
  assert(await plain.isVisible("video[controls]"))
  assert(await plain.isVisible("audio[controls]"))
  await plain.locator('.modes label:has([value="audio"])').click()
  assert(await plain.isVisible('.result a[download]'))
  await plain.click('label[for="prompts"]')
  assert(await plain.isVisible("figure .prompts img"))
  await plain.click('label[for="silent"]')
  assert(await plain.isVisible(".stage .silent img"))
  await plain.goto(new URL("compare.html", base).href)
  assert.equal(await plain.locator(".alternatives section:visible").count(), 6)
  console.log("Passed native media and comparisons without JavaScript")
} finally {
  await browser.close()
}
