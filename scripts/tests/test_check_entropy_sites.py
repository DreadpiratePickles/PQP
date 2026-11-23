"""Tests for scripts/check_entropy_sites.py."""
import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_entropy_sites as ces  # noqa: E402

IMPL = "impl<E: Entropy> Entropy for CheckedEntropy<E> {\n    fn fill(&mut self) {}\n}\n"
NODE_CALL = "fn make() { let e = CheckedEntropy::new(hw); }\n"


def make_repo(files):
    tmp = tempfile.TemporaryDirectory()
    root = pathlib.Path(tmp.name)
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(text, bytes):
            path.write_bytes(text)
        else:
            path.write_text(text, encoding="utf-8")
    return tmp, root


def run_main(args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = ces.main(args)
    return code, out.getvalue()


class SourceCleaningTests(unittest.TestCase):
    def test_comments_and_strings_are_blanked(self):
        code = ces.non_test_code('// impl Entropy for X {}\nlet s = "impl Entropy for Y {}";\n/* CheckedEntropy::new( */\n')
        self.assertEqual(ces.IMPL_RE.findall(code), [])
        self.assertEqual(ces.CALL_RE.findall(code), [])

    def test_raw_strings_chars_and_lifetimes(self):
        code = ces.non_test_code("fn f<'a>(x: &'a str) { let c = '{'; let r = r#\"impl Entropy for Z {\"#; }\n" + IMPL)
        self.assertEqual([m.group(1) for m in ces.IMPL_RE.finditer(code)], ["CheckedEntropy<E>"])

    def test_cfg_test_module_is_removed(self):
        code = ces.non_test_code(IMPL + "#[cfg(test)]\nmod tests {\n    impl Entropy for Fake { fn f() { if x { } } }\n}\n")
        self.assertEqual([m.group(1) for m in ces.IMPL_RE.finditer(code)], ["CheckedEntropy<E>"])

    def test_cfg_test_with_other_attribute_and_semicolon_item(self):
        code = ces.non_test_code("#[cfg(test)]\n#[allow(dead_code)]\nmod t { impl Entropy for A {} }\n#[cfg(test)]\nuse x::y;\n" + IMPL)
        self.assertEqual(len(ces.IMPL_RE.findall(code)), 1)

    def test_other_impls_do_not_match(self):
        code = ces.non_test_code("impl<E: Entropy> Drop for CheckedEntropy<E> {}\nimpl<T: Entropy> Foo for T {}\n")
        self.assertEqual(ces.IMPL_RE.findall(code), [])

    def test_unbalanced_cfg_test_block_is_an_error(self):
        with self.assertRaises(ces.ScanError):
            ces.non_test_code("#[cfg(test)]\nmod t {\n")

    def test_unsupported_cfg_form_is_an_error(self):
        for attr in ("#[cfg(any(test, feature = \"x\"))]", "#[cfg(not(test))]"):
            with self.assertRaises(ces.ScanError, msg=attr):
                ces.non_test_code(attr + "\nfn f() {}\n")

    def test_unterminated_string_is_an_error(self):
        with self.assertRaises(ces.ScanError):
            ces.non_test_code('let s = "abc;\n')


class RepositoryTests(unittest.TestCase):
    def check(self, files):
        tmp, root = make_repo(files)
        with tmp:
            return ces.check(root)

    def test_clean_repository_without_core(self):
        self.assertEqual(self.check({"crates/prim/src/entropy.rs": IMPL}), [])

    def test_second_implementation_is_a_finding(self):
        findings = self.check({"crates/prim/src/entropy.rs": IMPL, "crates/other/src/lib.rs": "impl Entropy for Sneaky {}\n"})
        self.assertEqual(len(findings), 1)
        self.assertIn("found 2", findings[0])

    def test_no_implementation_is_a_finding(self):
        self.assertEqual(len(self.check({"crates/prim/src/lib.rs": "fn f() {}\n"})), 1)

    def test_implementation_for_another_type_is_a_finding(self):
        findings = self.check({"crates/prim/src/lib.rs": "impl Entropy for HardwareRng {}\n"})
        self.assertIn("HardwareRng", findings[0])

    def test_test_only_implementations_and_test_directories_are_ignored(self):
        files = {
            "crates/prim/src/entropy.rs": IMPL + "#[cfg(test)]\nmod t { impl Entropy for F {} }\n",
            "crates/prim/src/lib.rs": "#[cfg(test)]\nmod tests;\n",
            "crates/prim/src/tests/helpers.rs": "impl Entropy for Helper {}\n",
            "crates/prim/src/tests/mod.rs": "mod helpers;\n",
            "crates/prim/tests/x.rs": "impl Entropy for Outside {}\n",
        }
        self.assertEqual(self.check(files), [])

    def test_call_before_core_exists_is_a_finding(self):
        findings = self.check({"crates/prim/src/entropy.rs": IMPL, "crates/sim/src/lib.rs": NODE_CALL})
        self.assertIn("before cairn-core exists", findings[0])

    def test_core_requires_exactly_one_call_in_node_rs(self):
        base = {"crates/prim/src/entropy.rs": IMPL, "crates/cairn-core/src/lib.rs": "pub mod node;\n"}
        self.assertEqual(self.check({**base, "crates/cairn-core/src/node.rs": NODE_CALL}), [])
        self.assertEqual(len(self.check({**base, "crates/cairn-core/src/node.rs": "fn f() {}\n"})), 1)
        self.assertEqual(len(self.check({**base, "crates/cairn-core/src/node.rs": NODE_CALL + NODE_CALL})), 1)
        self.assertEqual(len(self.check({**base, "crates/cairn-core/src/node.rs": NODE_CALL, "crates/cairn-core/src/other.rs": NODE_CALL})), 1)
        self.assertEqual(len(self.check({**base, "crates/cairn-core/src/other.rs": NODE_CALL})), 1)

    def test_call_in_test_code_or_comment_does_not_count(self):
        base = {"crates/prim/src/entropy.rs": IMPL, "crates/cairn-core/src/lib.rs": ""}
        node = NODE_CALL + "// CheckedEntropy::new(x)\n#[cfg(test)]\nmod t { fn g() { CheckedEntropy::new(y); } }\n"
        self.assertEqual(self.check({**base, "crates/cairn-core/src/node.rs": node}), [])

    def test_unreadable_file_is_a_finding_not_a_pass(self):
        findings = self.check({"crates/prim/src/entropy.rs": IMPL, "crates/prim/src/bad.rs": b"\xff\xfe\x00 not utf8"})
        self.assertTrue(any("cannot analyse" in f for f in findings))

    def test_missing_crates_directory_or_no_sources_is_an_error(self):
        tmp, root = make_repo({"README.md": "x"})
        with tmp, self.assertRaises(ces.ScanError):
            ces.check(root)
        tmp, root = make_repo({"crates/prim/Cargo.toml": ""})
        with tmp, self.assertRaises(ces.ScanError):
            ces.check(root)


class BypassShapeTests(unittest.TestCase):
    """The five shapes the Task 6 review built (each passed as clean before), and `br"..."`."""

    def found(self, files):
        tmp, root = make_repo({"crates/prim/src/entropy.rs": IMPL, **files})
        with tmp:
            return ces.check(root)

    def assert_one_finding(self, files, needle):
        findings = self.found(files)
        self.assertTrue(any(needle in f for f in findings), findings)

    def test_blanket_forwarding_impl_for_a_reference(self):
        self.assert_one_finding(
            {"crates/prim/src/fwd.rs": "impl<E: Entropy + ?Sized> Entropy for &mut E {\n    fn fill(&mut self) {}\n}\n"},
            "found 2")

    def test_impl_for_an_array_type(self):
        self.assert_one_finding({"crates/prim/src/arr.rs": "impl Entropy for [u8; 32] {}\n"}, "found 2")

    def test_impl_for_a_tuple_and_across_lines_with_a_where_clause(self):
        self.assert_one_finding({"crates/prim/src/t.rs": "impl Entropy for (A, B) {}\n"}, "found 2")
        self.assert_one_finding(
            {"crates/prim/src/w.rs": "impl<E>\n    crate::Entropy\nfor\n    Raw<E>\nwhere\n    E: Sized,\n{}\n"},
            "found 2")

    def test_impl_generated_by_a_macro(self):
        macro = "macro_rules! gen {\n    ($t:ty) => { impl Entropy for $t { fn fill(&mut self) {} } };\n}\ngen!(Raw);\n"
        findings = self.found({"crates/prim/src/m.rs": macro})
        self.assertTrue(any("must be written out" in f for f in findings), findings)
        trait_macro = "macro_rules! gen {\n    ($tr:path, $t:ty) => { impl $tr for $t {} };\n}\n"
        findings = self.found({"crates/prim/src/m2.rs": trait_macro})
        self.assertTrue(any("must be written out" in f for f in findings), findings)

    def test_macro_without_an_entropy_impl_is_fine(self):
        macro = "macro_rules! gen {\n    ($t:ty) => { impl Display for $t {} };\n}\n"
        self.assertEqual(self.found({"crates/prim/src/m.rs": macro}), [])

    def test_import_or_reexport_under_another_name(self):
        for text in ("use crate::Entropy as Src;\nimpl Src for Raw {}\n",
                     "pub use crate::entropy::{CheckedEntropy, Entropy as Rng};\n",
                     "use crate::Entropy as _;\n"):
            self.assert_one_finding({"crates/prim/src/a.rs": text}, "under another name")

    def test_a_compiled_file_named_tests_rs_is_scanned(self):
        files = {"crates/prim/src/lib.rs": "pub mod tests;\n", "crates/prim/src/tests.rs": "impl Entropy for Raw {}\n"}
        self.assert_one_finding(files, "found 2")
        gated = {"crates/prim/src/lib.rs": "#[cfg(test)]\npub mod tests;\n", "crates/prim/src/tests.rs": "impl Entropy for Raw {}\n"}
        self.assertEqual(self.found(gated), [])
        nested = {**gated, "crates/prim/src/tests.rs": "mod inner;\n", "crates/prim/src/tests/inner.rs": "impl Entropy for Raw {}\n"}
        self.assertEqual(self.found(nested), [])

    def test_a_path_attribute_to_a_missing_target_is_refused(self):
        self.assert_one_finding({"crates/prim/src/lib.rs": '#[path = "x.rs"]\nmod m;\n'}, "#[path] target does not exist")

    def test_an_in_crate_path_target_is_followed_and_scanned(self):
        decl = {"crates/prim/src/lib.rs": '#[path = "inner/x.rs"]\n#[allow(dead_code)]\npub(crate) mod m;\n'}
        self.assertEqual(self.found({**decl, "crates/prim/src/inner/x.rs": "fn f() {}\n"}), [])
        findings = self.found({**decl, "crates/prim/src/inner/x.rs": "impl Entropy for Raw {}\n"})
        self.assertEqual(len(findings), 1, findings)
        self.assertIn("found 2", findings[0])
        self.assertIn("crates/prim/src/inner/x.rs (Raw)", findings[0])

    def test_a_path_target_is_scanned_even_under_cfg_test(self):
        gated = {"crates/prim/src/lib.rs": '#[cfg(test)]\n#[path = "x.rs"]\nmod m;\n',
                 "crates/prim/src/x.rs": "impl Entropy for Raw {}\n"}
        self.assert_one_finding(gated, "found 2")
        # A `#[cfg(test)]` path declaration that reuses a production module's name does not
        # exempt that module's file.
        clash = {"crates/prim/src/lib.rs": 'pub mod node;\n#[cfg(test)]\n#[path = "stub.rs"]\nmod node;\n',
                 "crates/prim/src/node.rs": "impl Entropy for Raw {}\n", "crates/prim/src/stub.rs": "\n"}
        self.assert_one_finding(clash, "crates/prim/src/node.rs (Raw)")

    def test_a_path_target_outside_the_crate_src_is_refused(self):
        other_crate = {"crates/prim/src/lib.rs": '#[path = "../../other/src/x.rs"]\nmod m;\n',
                       "crates/other/src/x.rs": "fn f() {}\n"}
        self.assert_one_finding(other_crate, "outside the crate's src/")
        outside = {"crates/prim/src/lib.rs": '#[path = "../../../gen/x.rs"]\nmod m;\n', "gen/x.rs": "impl Entropy for Raw {}\n"}
        self.assert_one_finding(outside, "outside the crate's src/")
        self.assert_one_finding({"crates/prim/src/lib.rs": '#[path = "/abs/x.rs"]\nmod m;\n'}, "absolute")

    def test_unsupported_path_forms_are_refused(self):
        x = {"crates/prim/src/x.rs": "fn f() {}\n"}
        cases = {
            'mod a {\n    #[path = "x.rs"]\n    mod m;\n}\n': "inside a block",
            '#[path = r"x.rs"]\nmod m;\n': "plain, non-empty string",
            '#[path = "x.rs"]\nfn f() {}\n': "only on a `mod name;` declaration",
            '#[cfg_attr(unix, path = "x.rs")]\nmod m;\n': "#[cfg_attr]",
            '#![path = "x.rs"]\n': "inner #![path]",
        }
        for text, needle in cases.items():
            with self.subTest(text=text):
                self.assert_one_finding({"crates/prim/src/lib.rs": text, **x}, needle)
        nested = {"crates/prim/src/lib.rs": '#[path = "x.rs"]\nmod m;\n', "crates/prim/src/x.rs": "mod child;\n",
                  "crates/prim/src/child.rs": "fn f() {}\n"}
        self.assert_one_finding(nested, "a #[path] target declares a file module")

    def test_raw_byte_string_does_not_hide_code_after_it(self):
        text = 'fn f() { let a = br"\\"; }\nimpl Entropy for Raw {}\nfn g() { let b = "x"; }\n'
        self.assert_one_finding({"crates/prim/src/b.rs": text}, "found 2")
        for src in ('let a = br"x"; b', 'let a = cr#"x"y"#; b', 'let a = r"x"; b'):
            out = ces.blank_noise(src)
            self.assertEqual(len(out), len(src))
            self.assertTrue(out.startswith("let a = ") and out.endswith("; b"), out)
            self.assertEqual(out[8:-3].strip(), "", out)


class MainTests(unittest.TestCase):
    def test_exit_codes_and_no_traceback(self):
        tmp, root = make_repo({"crates/prim/src/entropy.rs": IMPL})
        with tmp:
            code, out = run_main([str(root)])
            self.assertEqual(code, 0, out)
        tmp, root = make_repo({"crates/prim/src/entropy.rs": IMPL + IMPL})
        with tmp:
            code, out = run_main([str(root)])
            self.assertEqual(code, 1)
            self.assertNotIn("Traceback", out)
        code, out = run_main(["/no/such/directory"])
        self.assertEqual(code, 1)
        self.assertNotIn("Traceback", out)
        self.assertEqual(run_main(["a", "b"])[0], 2)

    def test_the_real_repository_passes(self):
        code, out = run_main([])
        self.assertEqual(code, 0, out)


if __name__ == "__main__":
    unittest.main()
