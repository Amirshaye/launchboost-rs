"""Static guards for hosted-only graphics benchmark download."""
import re
import unittest
from pathlib import Path

class KritaWorkflowTest(unittest.TestCase):
    def test_publisher_digest_is_exact_sha256_and_required_before_extraction(self):
        workflow=(Path(__file__).resolve().parents[1]/".github"/"workflows"/"compare-krita.yml").read_text(encoding="utf-8")
        match=re.search(r"\$length -eq 227787916 -and \$hash -eq '([a-f0-9]{64})'",workflow)
        self.assertIsNotNone(match,"pinned publisher SHA-256 must be exactly 64 hex digits")
        self.assertIn("if (-not $verified) { throw",workflow)
        self.assertLess(workflow.index("if (-not $verified) { throw"),workflow.index("Expand-Archive -Path krita.zip"))
        self.assertIn("--proto '=https' --proto-redir '=https'",workflow)
