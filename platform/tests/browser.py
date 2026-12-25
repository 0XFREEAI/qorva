"""Public website smoke tests. Never starts a signer or submits a transaction."""
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
import os
import json
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
url = sys.argv[1] if len(sys.argv)>1 else "http://127.0.0.1:8738/"
with sync_playwright() as driver:
    browser = driver.chromium.launch(channel=os.environ.get("QORVA_CHROME"))
    for width in [375, 768, 1440]:
        page = browser.new_page(viewport={"width": width, "height": 920}, reduced_motion="reduce")
        errors = []
        requests = []
        page.on("request", lambda request: requests.append(request.url))
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.add_init_script(path=ROOT/"node_modules/axe-core/axe.min.js")
        page.goto(url)
        output = page.locator("#result")
        expect(output).to_contain_text("Transferred 25")
        versions = {name: tag for address in requests
                    if (match := re.search(r"/(app\.js|style\.css|worker\.js|compiler\.wasm)\?v=([a-f0-9]{20})$", address))
                    for name, tag in [match.groups()]}
        assert len(versions) == 4 and len(set(versions.values())) == 1, versions
        expect(page.locator("#count")).to_have_text("8/8")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.evaluate("document.fonts.ready")
        findings = page.evaluate("""async () => (await axe.run({
          runOnly:['wcag2a','wcag2aa','wcag21aa']
        })).violations.map(v=>[v.id,v.nodes.map(n=>n.target)])""")
        assert not findings, findings
        page.click("#motion")
        page.click("#motion")
        page.get_by_role("link", name="View proof").click()
        proofs = json.loads((ROOT/"devnet-beta.json").read_text())
        cards = page.locator("#deployments .deployment")
        expect(cards).to_have_count(2)
        for i, proof in enumerate(proofs):
            card = cards.nth(i)
            expect(card.locator("h3")).to_contain_text(proof["wallet"])
            expect(card.locator("a")).to_have_attribute("href",
                f"https://explorer.solana.com/tx/{proof['signature']}?cluster=devnet")
            card.locator("summary").click()
            expect(card.locator("code")).to_be_visible()
            expect(card.locator("code")).to_have_text(proof["sha256"])
            assert card.evaluate("el => el.scrollWidth <= el.clientWidth")
            card.locator("summary").click()
        page.click("#open")
        expect(page.locator("body")).to_have_class("focus")
        page.locator("#votes input").nth(1).uncheck()
        expect(output).to_contain_text("R_GUARD")
        expect(page.locator("#deploy")).to_be_disabled()
        page.locator("#votes input").first.check()
        expect(output).to_contain_text("Committed")
        page.click("#checks")
        expect(output.locator("details")).to_have_count(8)
        page.click("#output")
        page.click("#ir")
        expect(page.locator(".cm-content")).to_contain_text("schema")
        page.click("#rust")
        expect(page.locator(".cm-content")).to_contain_text("Native Solana")
        page.click("#policy")
        expect(page.locator(".cm-content")).to_contain_text("treasury")
        page.click("#source")
        page.locator(".cm-content").click()
        page.keyboard.press("Control+a")
        page.keyboard.insert_text("module invalid")
        expect(page.locator("#deploy")).to_be_disabled()
        page.keyboard.press("Control+Enter")
        expect(page.locator("#engine")).to_have_text("Check failed")
        page.click("#reset")
        page.click("#content button")
        expect(output).to_contain_text("Committed")
        page.select_option("#example","denied")
        expect(output).to_contain_text("missing protected operation guard")
        expect(page.locator("#deploy")).to_be_disabled()
        page.select_option("#example","bounded")
        expect(output).to_contain_text("Returned 42")
        page.select_option("#example","solana")
        expect(output).to_contain_text("Transferred 20")
        page.reload()
        expect(output).to_contain_text("Transferred 20")
        if width==1440:
            with page.expect_download() as download:
                page.click("#download")
            path = download.value.path()
            page.select_option("#example","guarded")
            expect(output).to_contain_text("Transferred 25")
            page.set_input_files("#file", path)
            page.click("#content button")
            expect(output).to_contain_text("Transferred 20")
        page.click("#deploy")
        expect(page.locator("#dialogTitle")).to_have_text("Connect wallet")
        expect(page.locator("#content")).to_contain_text("Phantom")
        expect(page.locator("#content")).to_contain_text("Solflare")
        expect(page.locator("#content a").first).to_have_attribute("target","_blank")
        page.keyboard.press("Escape")
        page.click("#open")
        page.locator("#dashboard summary").first.click()
        expect(page.locator("#dashboard details[open]")).to_have_count(1)
        with page.expect_download() as download:
            page.click("#report")
        assert download.value.suggested_filename.endswith("-review.json")
        assert not errors, errors
        print(width, "browser tests and axe checks passed")
        page.close()
    browser.close()
