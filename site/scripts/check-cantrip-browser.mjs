// Optional browser checks against a running Cantrip site. The static build
// and the byte-for-byte deployment check remain dependency-free.
import { strict as assert } from "node:assert"
import { chromium } from "playwright"

const base = new URL(process.argv[2])
const browser = await chromium.launch({ headless: true, channel: "chrome", args: ["--mute-audio"] })
try {
  for (const width of [390, 1440]) {
    const mobile = width === 390
    const page = await browser.newPage({
      viewport: { width, height: mobile ? 844 : 900 },
      colorScheme: mobile ? "dark" : "light",
      reducedMotion: "reduce",
    })
    const errors = []
    page.on("pageerror", error => errors.push(error.message))
    await page.goto(base.href)
    await page.waitForSelector('.print button[aria-label="Play animation"]')
    for (const [selector, button, seek] of [
      ["audio", ".listen", ".wave input"],
      ["video", ".clip-controls button", ".clip-controls input"],
    ]) {
      await page.click(button)
      await page.waitForFunction(tag => document.querySelector(tag).currentTime > 0, selector)
      await page.click(button)
      await page.locator(seek).press("End")
      await page.waitForFunction(tag => {
        const media = document.querySelector(tag)
        return media.paused && media.currentTime >= media.duration - 0.1
      }, selector)
    }
    for (const mode of ["raw", "elevate", "audio", "clean"]) {
      await page.locator(`.modes label:has([value="${mode}"])`).click()
      assert(await page.isVisible(`.result [data-mode="${mode}"]`))
      assert.equal(await page.isVisible("#demo .copy"), mode !== "audio")
    }

    await page.click('header a[href="#guide"]')
    for (const view of ["general", "models", "history", "meetings"]) {
      await page.click(`label[for="${view}"]`)
      const preview = page.locator(`figure .${view} img`)
      await preview.evaluate(image => image.decode())
      const bounds = await preview.boundingBox()
      assert(bounds && bounds.y >= 0 && bounds.y + bounds.height <= page.viewportSize().height, view)
    }
    await page.goto(new URL("#linux", base).href)
    await page.waitForSelector("#linux[open]")
    await page.click('header a[href="compare.html"]')
    await page.waitForSelector(".options [aria-current]")
    for (const link of await page.locator(".options a").all()) {
      await link.click()
      assert.equal(await link.getAttribute("href"), "#" + await page.locator(".alternatives section:visible").getAttribute("id"))
    }
    await page.goBack()
    await page.waitForSelector("#aqua-voice:visible")
    await page.reload()
    await page.waitForSelector("#aqua-voice:visible")
    assert((await page.locator(".options").boundingBox()).y >= 0)
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    assert.deepEqual(errors, [])
    await page.close()
    console.log(`Passed media, guide and comparisons at ${width}px`)
  }
  const plain = await browser.newPage({ javaScriptEnabled: false })
  await plain.goto(base.href)
  assert(await plain.isVisible("video[controls]"))
  assert(await plain.isVisible("audio[controls]"))
  await plain.goto(new URL("compare.html", base).href)
  assert.equal(await plain.locator(".alternatives section:visible").count(), 6)
  console.log("Passed native media and comparisons without JavaScript")
} finally {
  await browser.close()
}
