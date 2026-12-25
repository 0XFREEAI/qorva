import unittest
import sys
import base64
import tempfile
from pathlib import Path
import time
import threading
import http.client
from unittest.mock import patch, Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import serve


class SignerTests(unittest.TestCase):
    def test_build_request(self):
        req = dict(source="source", policy="{}", voters=["owner", "backup"], qirHash="0"*64)
        serve.validate(req)
        for changed in [dict(rpc="other"), dict(voters=["owner"]), dict(voters=["owner", "owner"]),
                        dict(source=""), dict(policy="x"*32769), dict(qirHash="invalid")]:
            with self.assertRaises(serve.Refused):
                serve.validate(req | changed)

    def test_requires_devnet(self):
        with patch("serve.rpc", return_value="other"):
            with self.assertRaises(serve.Refused):
                serve.devnet()

    def test_reject_stale_used_substituted_build(self):
        with tempfile.TemporaryDirectory() as tmp, patch("serve.command", return_value="payer") as command, \
                patch("serve.devnet"):
            path = Path(tmp)
            signer = serve.Deployer(None, "key", path)
            (path/"out").mkdir()
            (path/"out/qorva_vault.so").write_bytes(b"changed")
            info = {"token": "one", "sha256": serve.digest(b"compiled")}
            for offset, token, used in [(601, "one", False), (0, "two", False),
                                        (0, "one", True), (0, "one", False)]:
                signer.plan = path, info, time.monotonic()-offset
                signer.used = used
                with self.assertRaises(serve.Refused):
                    signer.deploy({"token": token})
            command.assert_called_once()

    def test_finalized_bytes_and_authority(self):
        payer = "1"*32
        header = bytes([2, 0, 0, 0])+bytes(32)
        body = bytes([3])+bytes(11)+bytes([1])+bytes(32)+b"elf"

        def reply(data, flag):
            return {"value": dict(owner=serve.LOADER, executable=flag,
                                  data=[base64.b64encode(data).decode(), "base64"])}
        with patch("serve.rpc", side_effect=[reply(header, True), reply(body, False)]):
            self.assertEqual(serve.verify_program("pid", payer, b"elf"), payer)
        for changed in (body[:-1], body+b"z", body[:12]+bytes(33)+body[45:]):
            with patch("serve.rpc", side_effect=[reply(header, True), reply(changed, False)]):
                with self.assertRaises(serve.Refused):
                    serve.verify_program("pid", payer, b"elf")

    def test_buffer_requires_exact_size_and_authority(self):
        payer = "1"*32
        data = bytes([1,0,0,0,1])+bytes(32)+b"elf"
        info = {"value": dict(owner=serve.LOADER, executable=False, lamports=123,
                              data=[base64.b64encode(data).decode(), "base64"])}
        with patch("serve.rpc", return_value=info):
            self.assertEqual(serve.check_buffer("address", payer, 3), (123, b"elf"))
            for owner, size in [(payer, 4), ("1"*31+"2", 3)]:
                with self.assertRaises(serve.Refused):
                    serve.check_buffer("address", owner, size)

    def test_resume_only_writes_changed_chunks(self):
        from pacing import writes
        image = b"a"*900+b"b"*900+b"c"*5
        self.assertEqual(list(writes(image, image)), [])
        self.assertEqual(list(writes(b"a"*900+bytes(905), image)), [(900,b"b"*900),(1800,b"c"*5)])
        with self.assertRaises(ValueError):
            list(writes(image[:-1], image))

    def test_origin_and_host(self):
        server = serve.ThreadingHTTPServer(("127.0.0.1", 0), serve.Handler)
        server.signer = Mock(lock=threading.Lock())
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            headers = {"Content-Type": "application/json", "Host": serve.ADDRESS,
                       "Origin": "http://"+serve.ADDRESS, "X-Qorva": "preview"}
            for h in [{"Origin": "https://example.org"}, {"Host": "other"},
                      {"Content-Type": "text/plain"}, {"X-Qorva": ""}]:
                conn = http.client.HTTPConnection(*server.server_address, timeout=3)
                conn.request("POST", "/deploy", "{}", headers | h)
                self.assertEqual(conn.getresponse().status, 403)
                conn.close()
            server.signer.deploy.assert_not_called()
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    unittest.main()
