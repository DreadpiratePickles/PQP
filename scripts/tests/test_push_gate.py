"""The secret scan must fail on a planted credential and pass on a clean file."""
import pathlib
import shutil
import subprocess
import tempfile
import unittest


def fake_credential_line() -> str:
    # Assembled at run time so no credential-shaped literal sits in this file.
    pieces = ["aB3dE", "f9Gh1", "Jk7Lm", "N2pQr", "S5tUv", "W8xYz", "C4bD6", "eF0gH"]
    return "api" + "_" + "key" + ' = "' + "".join(pieces) + '"\n'


def git(repo, *args):
    subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True)


def scan(repo):
    return subprocess.run(["gitleaks", "detect", "--no-banner"], cwd=repo, capture_output=True, text=True)


class PushGateTests(unittest.TestCase):
    def make_repo(self, content):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        repo = pathlib.Path(tmp.name)
        git(repo, "init", "-q")
        (repo / "config.txt").write_text(content, encoding="utf-8")
        git(repo, "add", "config.txt")
        git(repo, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "x")
        return repo

    def setUp(self):
        if shutil.which("gitleaks") is None:
            self.fail("gitleaks is not on the PATH: install it (brew install gitleaks); the push gate cannot run without it")

    def test_push_check_fails_on_planted_key(self):
        result = scan(self.make_repo(fake_credential_line()))
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_push_check_passes_on_clean_file(self):
        result = scan(self.make_repo("nothing secret here\n"))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
