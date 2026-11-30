"""Cut `Session::recv` out of session.rs (it moves to session/receive.rs)."""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()
start = text.index("    pub fn recv<M: Medium, E: Entropy>(")
end = text.index("    fn proposal_due(&self) -> bool {")
text = text[:start] + text[end:]
path.write_text(text)
print("cut", end - start, "bytes")
