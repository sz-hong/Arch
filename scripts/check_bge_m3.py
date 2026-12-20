"""Exercise the installer with local byte streams only."""

import hashlib
from io import BytesIO
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import bge_m3


class Provisioning(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.folder = Path(directory.name) / "model"
        self.files = {"onnx/model_int8.onnx": b"test export", "tokenizer.json": b"vocabulary"}

        def record(name):
            data = self.files[name]
            return name, len(data), hashlib.sha256(data).hexdigest()

        self.enterContext(patch.dict(bge_m3.MODELS, {"int8": record("onnx/model_int8.onnx")}))
        self.enterContext(patch.object(bge_m3, "TOKENIZER", record("tokenizer.json")))

        def download(url, timeout):
            self.assertTrue(
                url.startswith(f"https://huggingface.co/Xenova/bge-m3/resolve/{bge_m3.REVISION}/")
            )
            response = BytesIO(self.files[url.removeprefix(bge_m3.BASE + "/")])
            response.status = 200
            response.url = url
            return response

        self.enterContext(patch.object(bge_m3.urllib.request, "urlopen", download))

    def test_verified_install(self):
        bge_m3.fetch(self.folder, "int8")
        self.assertEqual((self.folder / "model.onnx").read_bytes(), b"test export")
        expected = "arch-bge-m3-cls-l2-v1:" + ":".join(
            hashlib.sha256(v).hexdigest() for v in self.files.values()
        )
        self.assertEqual(bge_m3.verify(self.folder, "int8"), hashlib.sha256(expected.encode()).hexdigest())
        with self.assertRaises(FileExistsError):
            bge_m3.fetch(self.folder, "int8")

    def test_reject_corruption(self):
        for data in (b"VOCABULARY", b"short", b"vocabulary plus"):
            self.files["tokenizer.json"] = data
            with self.assertRaises(ValueError):
                bge_m3.fetch(self.folder, "int8")
            self.assertEqual(list(self.folder.parent.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
