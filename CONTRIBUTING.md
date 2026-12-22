# Contributing

Use a small synthetic input. Identify whether the issue concerns a
member boundary, a block, a code group or one operation. Run the entire
[quickstart](README.md#quickstart) on x86-64 Linux from a clean checkout.
Include the compiler revision, build exit code and comparison totals.

Keep the AnTT model, contract and independent test aligned. Do not remove
an obligation, add a precondition to exclude a failing case or skip a
proof. Explain how a deliberate wrong result fails the unchanged contract.
Add an oracle case and a regression at the public boundary where possible.

Submit source changes under GPL-3.0-only. Keep downloaded sources, build
products, private fixtures and credentials out of the tree. Use the
[security channel](SECURITY.md) for a security-sensitive report.
