"""Exercise a disposable validator with a Wallet Standard double, never a real wallet."""
from pathlib import Path
import sys
import json
import os
import tempfile
from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"tools/solana"))
import localnet as net

GENESIS = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG"


def main(name):
    assert name in ("Phantom", "Solflare")
    assert net.URL == "http://127.0.0.1:18899" and net.rpc("getGenesisHash") != GENESIS
    local = net.Local()
    vault = net.Vault("solana", "treasury-v2", 2)
    vault.refund = local.payer.pubkey()
    payer = str(vault.refund)
    net.rpc("requestAirdrop", payer, 1000000000)
    mapping = {field: str(key.pubkey()) for field, key in zip(
        ["mint", "source", "destination", "beneficiary", "owner", "guardian", "backup"],
        [vault.mint, vault.source, vault.dest, vault.beneficiary, *vault.voters])}
    mapping["decimals"] = 0

    def forward(route):
        req = route.request.post_data_json
        # The replacement is confined to this test context. No configurable production cluster.
        try:
            method = req["method"]
            result = GENESIS if method == "getGenesisHash" else net.rpc(method, *req["params"])
            route.fulfill(json={"id": req["id"], "jsonrpc": "2.0", "result": result})
        except Exception as exc:
            print(str(exc)[:600])
            route.fulfill(status=500)

    with sync_playwright() as driver:
        browser = driver.chromium.launch(channel=os.environ.get("QORVA_CHROME"))
        page = browser.new_page(reduced_motion="reduce")
        page.on("pageerror", lambda e: print(e))
        page.route("https://api.devnet.solana.com/**", forward)
        page.add_init_script(path=Path(__file__).with_name("wallet.js"))
        page.expose_function("testSign", lambda b: list(bytes(local.payer.sign_message(bytes(b)))))
        page.goto("http://127.0.0.1:8738/#ide")
        expect(page.locator("#result")).to_contain_text("Transferred 25", timeout=15000)
        page.evaluate("([n,a])=>testWallet(n,a,b=>testSign(Array.from(b)))", [name, payer])
        page.select_option("#example", "solana")
        page.click("#policy")
        page.locator(".cm-content").click()
        page.keyboard.press("Control+a")
        page.keyboard.insert_text((ROOT/"examples/treasury-v2.json").read_text())
        page.keyboard.press("Control+Enter")
        expect(page.locator("#result")).to_contain_text("Transferred 20")
        click = lambda s: page.locator("#content").get_by_role("button", name=s, exact=True).last.click()
        page.click("#wallet")
        page.locator(".provider").click()
        expect(page.locator("#wallet")).to_contain_text(payer[:4])
        page.evaluate("testDisconnect()")
        expect(page.locator("#wallet")).to_have_text("Connect wallet")
        page.click("#deploy")
        page.locator(".provider").click()
        try:
            page.locator("#content summary").click(timeout=6000)
            page.locator("#content textarea").fill(json.dumps(mapping))
            click("Review new mapping")
            expect(page.locator("#content textarea")).to_have_value(json.dumps(mapping, indent=2))
            expect(page.locator("#content")).to_contain_text("0/88")
            page.evaluate("window.decline=true")
            click("Deploy to devnet")
            expect(page.locator("#content")).to_contain_text("Approval declined")
            click("Check status")
            expect(page.locator("#content")).to_contain_text("The wallet declined the signing request.")
            if name == "Solflare":
                page.evaluate("window.adjustBudget=100000; window.overrideLimit=400000")
                click("Deploy to devnet")
                expect(page.locator("#content")).to_contain_text("40000 priority lamports")
                click("Check status")
                expect(page.locator("#content")).to_contain_text("0/88")
                page.evaluate("window.overrideLimit=0")
                click("Deploy to devnet")
                expect(page.locator("#content")).to_contain_text("5000 priority lamports")
                click("Check status")
                expect(page.locator("#content")).to_contain_text("0/88")
                fee = page.get_by_label("Allow Solflare priority fees")
                expect(fee).not_to_be_checked()
                fee.check()
                expect(page.locator("#content")).to_contain_text("Estimated total at the fee cap")
                page.get_by_label("Wait for my click").check()
                click("Open Solflare · 1 transaction")
                expect(page.locator("#content")).to_contain_text("1/88", timeout=30000)
                expect(fee).to_be_checked()
                click("Open Solflare · 1 transaction")
                expect(page.locator("#content")).to_contain_text("2/88", timeout=30000)
                singles = page.get_by_label("Request one transaction")
                singles.check()
                click("Open Solflare · 1 transaction")
                expect(page.locator("#content")).to_contain_text("3/88", timeout=30000)
                expect(singles).to_be_checked()
                singles.uncheck()
                expect(page.locator("#content")).to_contain_text("Open Solflare · 5 transactions")
                page.get_by_label("Wait for my click").uncheck()
                page.evaluate("window.stopAt=2")
            else:
                page.evaluate("window.stopAt=3")
            click("Resume deployment" if name == "Solflare" else "Deploy to devnet")
            expect(page.locator("#content")).to_contain_text("Approval declined", timeout=90000)
            click("Check status")
            completed = 8 if name == "Solflare" else 21
            expect(page.locator("#content")).to_contain_text(f"{88-completed} transactions")
            expect(page.locator("#content")).to_contain_text(f"{completed}/88")
            if name == "Phantom":
                page.get_by_label("Wait for my click").check()
                for done, count in [(21, 20), (41, 20), (61, 20), (81, 6), (87, 1)]:
                    expect(page.locator("#content")).to_contain_text(f"{done}/88",timeout=60000)
                    expect(page.locator("#content")).to_contain_text("No timer is running")
                    expect(page.get_by_label("Wait for my click")).to_be_checked()
                    click(f"Open Phantom · {count} transaction" + ("s" if count > 1 else ""))
                    expect(page.locator("progress")).to_have_attribute("max", "88")
            else:
                expect(fee).not_to_be_checked()
                fee.check()
                click("Resume deployment")
                expect(page.locator("progress")).to_have_attribute("max","88")
                expect(page.locator("progress")).to_have_attribute("value",str(completed))
            expect(page.locator("#close")).to_be_enabled(timeout=240000)
            assert "verified" in page.inner_text("#dialogTitle")
            with page.expect_download() as download:
                click("Download receipt")
            record = json.loads(download.value.path().read_text())
            print(name, record["program"], record["sha256"], flush=True)
        except Exception:
            print(page.inner_text("#modal")[:1200])
            raise
        browser.close()
    vault.program = net.Pubkey.from_string(record["program"])
    vault.state, vault.bump = net.Pubkey.find_program_address([b"qorva-v1", bytes(vault.mint.pubkey())], vault.program)
    vault.manifest = {"binding_sha256":record["binding"]}
    vault.reference = {"events":[{"amount":20}],"value":20,"balances":{"source":80,"destination":20,"remaining":40}}
    with tempfile.TemporaryDirectory() as folder:
        vault.elf = Path(folder)/"linked.so"
        vault.elf.write_bytes(net.account(net.Pubkey.from_string(record["programData"]))[1][45:])
        assert net.sha(vault.elf) == record["sha256"]
        outcome = vault.exercise(local)
        assert outcome["payments"] == 3 and outcome["retirement"]["terminal"]
        print(name, len(local.records), "validator cases passed")


if __name__ == "__main__":
    main(sys.argv[1])
